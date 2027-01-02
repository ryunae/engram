//! 프로젝트 페이지, 프로젝트 목록, 캔버스.

use super::*;

const REVIEW_DAYS: i64 = 14;
/// 사람 틀(088)의 소속 칸 이름. 값은 거래처나 프로젝트 행 번호다.
pub(crate) const ORG: &str = "소속";
/// 사람, 장소 틀(088)의 메모 칸 이름.
pub(crate) const MEMO: &str = "메모";
/// 프로젝트의 내장 칸 「저장소」(owner/name 목록). 저장소 세션의 프로젝트를 정한다(`core.repo_project`). 주인만 바꾼다.
pub(crate) const REPOS: &str = "저장소";
/// 프로젝트 화면이 받는 변경 기록 줄 수.
pub const CHANGES_ASKED: i128 = 20;
const REVIEW_ACTS: [(&str, &str); 3] = [("keep", "계속"), ("hold", "보류"), ("finish", "완료")];
const STAGES: [&str; 5] = ["계획중", "진행중", "완료", "보류", "보관"];
const SHELVED: [(&str, &str, &[&str]); 2] = [("paused", "보류", &["보류"]), ("ended", "완료/보관", &["완료", "보관"])];
const WHO_SHELVED: [(&str, &str, &[&str]); 1] = [("ended", "보관", &["보관"])];

fn head_rows(p: &Value, areas: &[Value]) -> R<Vec<String>> {
    // 종류는 늘 보이고, 나머지는 값이 있을 때만 줄을 낸다. 이름·상태·마감·요약은 바로 고치는 칸이다
    let kind = at(p, "type")?;
    let form = if truthy(kind) { format!(" | 양식 {}", e(s_of(kind)?)) } else { String::new() };
    let parent = at(p, "parent")?;
    // 자식 영역은 「하위」가 아니라 「작은 영역」 줄에 남은 일 수와 함께 선다
    let (mut subs, mut children) = (Vec::new(), Vec::new());
    for c in items(at(p, "children")?)? {
        if is(at(c, "subkind")?, "area") {
            subs.push(format!(r#"{} <span class="m">남은 일 {}</span>"#, project_a(c)?, int_get(c, "open", 0)?));
        } else if is(at(c, "subkind")?, "drawer") {
            // 서랍은 진행하는 일이 아니라 상태 대신 종류를 적는다
            children.push(format!(r#"{} <span class="m">서랍</span>"#, project_a(c)?));
        } else {
            children.push(format!(r#"{} <span class="m">{}</span>"#, project_a(c)?, es(c, "status")?));
        }
    }
    let area = is(at(p, "subkind")?, "area");
    let up_area = truthy(parent) && is(at(parent, "subkind")?, "area");
    let rows = [
        ("종류", e(cli::subkind_word(at(p, "subkind")?)?) + &form),
        ("별칭", e(&joined(at(p, "aliases")?, ", ")?)),
        ("상위 프로젝트", if truthy(parent) && !up_area { project_a(parent)? } else { String::new() }),
        // 영역이면 큰 영역 고르기. 작은 영역을 가진 큰 영역은 남의 밑에 못 가니(DB 가 거절) 칸을 내지 않는다
        ("큰 영역", if area && subs.is_empty() { area_pick(p, areas)? } else { String::new() }),
        ("작은 영역", subs.join(", ")),
        ("하위", children.join(", ")),
    ];
    Ok(rows.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!(r#"<p><span class="m">{k}</span> {v}</p>"#)).collect())
}

/// 작은 영역 페이지의 큰 영역 줄: 고르는 칸 하나(이름이 두 번 서지 않게 링크는 두지 않는다, 2026-12-18). 칸은 양식 칸과 같은 모양(`fields`)이다. 후보는 부모가 없는 다른 영역과 「큰 영역 없음」이다.
/// 고르면 바로 `adopt` 를 보낸다(빈 값은 떼기, edit.js). `areas` 는 `/projects` 의 영역 줄(parent_id 포함)이다.
fn area_pick(p: &Value, areas: &[Value]) -> R<String> {
    let id = str_of(at(p, "id")?);
    let parent = at(p, "parent")?;
    let now = if truthy(parent) { str_of(at(parent, "id")?) } else { String::new() };
    let mut picks = vec![(String::new(), "큰 영역 없음".to_owned())];
    for a in areas {
        let aid = get(a, "id")?;
        if matches!(aid, Value::Null) || str_of(aid) == id || truthy(get(a, "parent_id")?) {
            continue;
        }
        picks.push((str_of(aid), s_of(at(a, "name")?)?.to_owned()));
    }
    if !now.is_empty() && !picks.iter().any(|(k, _)| *k == now) {
        picks.push((now.clone(), s_of(at(parent, "name")?)?.to_owned()));
    }
    let options: String = picks
        .iter()
        .map(|(k, n)| format!(r#"<option value="{k}"{}>{}</option>"#, if *k == now { " selected" } else { "" }, e(n)))
        .collect();
    Ok(format!(
        r#"<span class="upick fields" data-id="{id}"><select class="adopt" aria-label="큰 영역">{options}</select> <span class="said" role="status"></span></span>"#
    ))
}

pub fn project_task(it: &Value, status: &str, place: bool, work: &Value) -> R<String> {
    let key = match status {
        "done" => "done",
        "cancelled" => "dropped",
        _ => "open",
    };
    // 예외 상태(막힘, 검토, 만료)만 칩으로 앞에 두고(봇 화면, 개발 보드와 같은 클래스), 나머지는 글로 잇는다
    let (mut chips, mut bits) = (String::new(), Vec::new());
    if status == "blocked" {
        let props = if truthy(work) { get(work, "props")? } else { &Value::Null };
        chips += &state_chip(if truthy(props) { cli::blocked_word(props)? } else { "막힘" });
        chips += " ";
    }
    let day = at(it, "day")?;
    // 날짜가 없으면 그리지 않는다(값 없는 줄은 비운다)
    if truthy(day) {
        bits.push(cli::md(day)?);
    }
    // 큰 영역 페이지에서는 어느 작은 영역 것인지 앞에 붙인다(「작은 영역 › 프로젝트」)
    let sub = get(it, "sub_area")?;
    let sub = if truthy(sub) { Some(s_of(sub)?) } else { None };
    let project = if place && truthy(at(it, "project")?) { Some(s_of(at(it, "project")?)?) } else { None };
    match (sub, project) {
        (Some(a), Some(p)) => bits.push(format!("{a} > {p}")),
        (Some(a), None) => bits.push(a.to_owned()),
        (None, Some(p)) => bits.push(p.to_owned()),
        (None, None) => {}
    }
    let mut expired = false;
    if truthy(work) {
        let stage = at(work, "stage")?;
        // 칩은 손이 가야 하는 단계(검토, 만료)에만 단다. 진행은 맡은 봇 이름으로 보이고, 대기(앞일을 기다림)는 흐린 글자다(UI 규칙 6)
        if ["review", "expired"].iter().any(|k| is(stage, k)) {
            chips += &state_chip(cli::stage_word(stage)?);
            chips += " ";
        } else if is(stage, "waiting") {
            bits.push(cli::stage_word(stage)?.to_owned());
        }
        let who = at(work, "assignee")?;
        if truthy(who) {
            bits.push(s_of(who)?.to_owned());
        }
        expired = is(stage, "expired");
    }
    let unlock = if expired { unlock_button(at(it, "id")?)? } else { String::new() };
    // 버튼은 줄 끝 칸 안에 넣는다. 형제로 넘기면 3칸 격자의 다음 줄 기호 칸으로 밀려 세로로 깨진다
    let inner = format!("{chips}{}{unlock}", e(&bits.join(" | ")));
    // 작은 영역 이름표는 길어서 폰에서는 제목 아래 줄로 내린다(page.css .badge.sub)
    let class = if sub.is_some() { "badge sub" } else { "badge" };
    let badge = if inner.is_empty() { String::new() } else { format!(r#"<span class="{class}">{}</span>"#, inner.trim_end()) };
    task_row(key, it, &badge, true, false)
}

/// `(work or {}).get("items", [])`.
fn work_list<'a>(work: &'a Value, k: &str) -> R<&'a [Value]> {
    if !truthy(work) {
        return Ok(&[]);
    }
    match cli::get_key(work, k)? {
        Some(v) => items(v),
        None => Ok(&[]),
    }
}

pub fn project_body(d: &Value, owner: &Value, types: &Value, today: Option<Date>, work: &Value) -> R<String> {
    let p = at(d, "project")?;
    let area = is(at(p, "subkind")?, "area"); // 영역은 이어진 프로젝트 안의 일까지 모으니 어느 프로젝트의 일인지 보인다
    // 사람, 장소 페이지: 이어진 일은 여러 프로젝트의 일이라 어느 프로젝트인지 보이고, 영역, 캔버스, 작업일지 칸이 없다
    let who = WHO_KINDS.iter().any(|k| is(at(p, "subkind").unwrap_or(&Value::Null), k));
    let place = is(at(p, "subkind")?, "place");
    // 서랍 페이지: 할 일과 일정이 못 사는 노트 묶음이라 할 일 칸, 진행 줄, 마감, 저장소, 캔버스가 없다(DB 가 거절하는 것을 화면이 권하지 않는다)
    let drawer = is(at(p, "subkind")?, "drawer");
    let names = get(d, "names")?;
    let board: IndexMap<String, &Value> = work_list(work, "items")?.iter().map(|r| Ok((str_of(at(r, "id")?), r))).collect::<R<_>>()?;
    let mut open_rows = Vec::new();
    for s in ["todo", "blocked"] {
        for it in items(at(d, s)?)? {
            let got = board.get(&str_of(at(it, "id")?)).copied().unwrap_or(&Value::Null);
            open_rows.push(project_task(it, s, area || who, got)?);
        }
    }
    let shut = |k: &str, status: &str| {
        items(at(d, k)?)?.iter().map(|it| project_task(it, status, area || who, &Value::Null)).collect::<R<Vec<_>>>()
    };
    let (done_rows, drop_rows) = (shut("done", "done")?, shut("cancelled", "cancelled")?);
    let mut fold = String::new();
    if !done_rows.is_empty() || !drop_rows.is_empty() {
        fold = format!(
            r#"<details id="closed"><summary>완료 {} | 취소 {}</summary>{}{}</details>"#,
            done_rows.len(),
            drop_rows.len(),
            log(&done_rows, ""),
            log(&drop_rows, "")
        );
    }
    let add = match today {
        Some(t) => add_form(None, t, names, Some(p))?,
        None => String::new(),
    };
    let list = if !open_rows.is_empty() || fold.is_empty() { log(&open_rows, "할 일이 없어요") } else { String::new() };
    let tasks = if drawer {
        String::new()
    } else {
        card("task", "할 일", format!("남음 {}", open_rows.len()), &format!("{add}{list}{fold}{SAID}"))
    };
    let dated = |it: &Value| {
        let day = at(it, "day")?;
        note_li(it, owner, if truthy(day) { Some(cli::md(day)?) } else { None })
    };
    // 본문에서 이 행을 언급한 글은 「언급된 글」에 따로 모은다. 최근에 언급한 것이 위다
    let (mut said, links): (Vec<_>, Vec<_>) = shown_links(at(d, "links")?, &[])?
        .into_iter()
        .partition(|(x, arrow)| *arrow == "&lt;-" && get(x, "kind").is_ok_and(|k| is(k, "mention")));
    said.reverse();
    let changes = at(d, "changes")?;
    // 화면은 최근 CHANGES_ASKED 줄까지만 받는다. 꽉 찼으면 더 있을 수 있으니 전체 수처럼 읽히지 않게 「최근」을 붙인다
    let n = cli::len(changes)?;
    // 「봇이 한 일」과 같은 칸 모양이다. 여러 사람의 줄이 섞이므로 줄마다 이름표를 단다.
    // 묶음(details)에 bot 을 붙이면 머리 줄에 접기 화살표가 하나 더 생긴다. 안쪽 칸에만 붙여 날짜 소제목 모양을 빌린다
    let drawn = feed::feed(items(changes)?, owner, true, Some(s_of(at(p, "name")?)?))?;
    let changes = format!(
        r#"<details id="changes"><summary>변경 기록 <span class="m">{}{n}개</span></summary><div class="bot">{}{}</div></details>"#,
        if n >= CHANGES_ASKED { "최근 " } else { "" },
        flow_switch(&Value::str("changes"), drawn.folded)?,
        if n == 0 { r#"<p class="m">변경 기록이 없어요</p>"#.to_owned() } else { drawn.html }
    );
    let area_rows = match if truthy(names) { cli::get_key(names, "area")? } else { None } {
        Some(v) => items(v)?,
        None => &[],
    };
    let rows = head_rows(p, area_rows)?;
    let id = at(p, "id")?;
    let split = rows.len().min(1);
    let area_part = if area || who {
        String::new()
    } else {
        let names = if truthy(names) { cli::get_key(names, "area")? } else { None };
        area_box(p, names.unwrap_or(&Value::List(Vec::new())))?
    };
    let (n_done, n_todo, n_blocked) = (cli::len(at(d, "done")?)?, cli::len(at(d, "todo")?)?, cli::len(at(d, "blocked")?)?);
    // PM 이 받는 것은 틀이 프로젝트인 것뿐이다(core.pm_projects)
    let pm = if is(at(p, "subkind")?, "project") { pm_open(get(d, "pm")?, &str_of(id))? } else { String::new() };
    let canvas = if who || drawer {
        String::new()
    } else {
        format!(r#"<p><a class="go" href="/canvas/{}">{}</a>{pm}</p>"#, str_of(id), go_label("캔버스로 보기 >"))
    };
    let orgs = if is(at(p, "subkind")?, "person") { Some(org_choices(names)?) } else { None };
    let info = format!(
        r#"{}{}{}{area_part}{}{canvas}"#,
        if drawer { String::new() } else { progress_line(n_done, n_todo, n_blocked, at(p, "due")?, today)? },
        kv(&rows[..split]),
        pedit_form_at(p, &statuses_of(p, types)?, who, orgs.as_deref())?,
        kv(&rows[split..]),
    );
    // 큰 제목이 곧 이름 칸이다. 「정보」의 이름 줄은 숨겨 두고, 제목을 누르면 열린다(항목 화면과 같다, edit.js).
    // 보관한 사람, 장소는 제목 옆에 상태 알약을 단다(보관하면 @ 후보에서 빠진다)
    let title = format!(r#"<h1 class="ttl" tabindex="0" role="button" aria-label="이름 수정">{}</h1>"#, es(p, "name")?);
    let title = if who && is(get(p, "stage")?, "보관") {
        format!(
            r#"<div class="head">{title}{}</div>"#,
            pill("m", &format!("{} | {}", cli::subkind_word(at(p, "subkind")?)?, s_of(at(p, "status")?)?))
        )
    } else {
        title
    };
    let mut out = format!(r#"{title}<div class="sheet">{}"#, card("project", "정보", "", &info));
    let events = get(d, "events")?;
    let events = if truthy(events) {
        let rows = items(events)?.iter().map(event_li).collect::<R<Vec<_>>>()?;
        card("event", "일정", rows.len(), &log(&rows, ""))
    } else {
        String::new()
    };
    // 장소는 일정이 먼저다
    out += &if place { format!("{events}{tasks}") } else { format!("{tasks}{events}") };
    out += &said_card(&said)?;
    // 비어 있고 여기서 더할 수도 없는 구역(언급된 글, 노트, 연결)은 내지 않는다(UI 규칙 5)
    let notes = items(at(d, "notes")?)?;
    if !notes.is_empty() {
        out += &card("note", "노트", notes.len(), &listed(notes, |it| dated(it), "")?);
    }
    if !who {
        let journal = items(at(d, "journal")?)?;
        let list = if journal.is_empty() { String::new() } else { listed(journal, |it| dated(it), "")? };
        out += &card("journal", "최근 작업일지", journal.len(), &(log_form(id)? + &list));
    }
    out += &links_card(&links, "")?;
    // 되돌릴 수 없는 단추는 매일 보는 머리 칸이 아니라 맨 아래 접힌 칸에 둔다(노트 더보기 메뉴와 같은 원칙)
    Ok(out
        + &format!(
            r#"<section class="card changes">{changes}</section><section class="card pwipe"><details id="wipe"><summary>지우기</summary>{}</details></section></div>"#,
            wipe_box(id, "project")?
        ))
}

/// 「언급된 글」: 본문에 이 행을 [[ ]] 나 @ 로 적은 노트, 작업일지, 할 일. 프로젝트, 영역, 거래처, 사람, 장소 페이지가 같이 쓴다.
fn said_card(said: &[(&Value, &str)]) -> R<String> {
    if said.is_empty() {
        return Ok(String::new());
    }
    let mut rows = Vec::new();
    for (x, _) in said {
        let it = at(x, "item")?;
        rows.push(LRow {
            key: format!("said:{}", str_of(at(it, "id")?)),
            href: Some(format!("/item/{}", str_of(at(it, "id")?))),
            title: s_of(at(it, "title")?)?.to_owned(),
            chip: String::new(),
            meta: vec![cli::kind_word(at(it, "kind")?)?.to_owned()],
            dim: false,
        });
    }
    Ok(card("note", "언급된 글", rows.len(), &lrows(&rows)))
}

/// 사람의 소속으로 고를 수 있는 행: 거래처, 프로젝트(이름순). names 는 /projects?subkinds= 의 답이다.
fn org_choices(names: &Value) -> R<Vec<(String, String)>> {
    let mut out = Vec::new();
    for k in ["client", "project"] {
        let list = if truthy(names) { cli::get_key(names, k)? } else { None };
        for r in list.map_or(Ok(&[][..]), items)? {
            if !matches!(get(r, "id")?, Value::Null) {
                out.push((str_of(at(r, "id")?), s_of(at(r, "name")?)?.to_owned()));
            }
        }
    }
    Ok(out)
}

/// 프로젝트 머리의 진행 한 줄: 막대, 남은 일과 완료 수, 마감까지 남은 날. 할 일도 마감도 없으면 줄을 내지 않는다.
fn progress_line(done: i128, todo: i128, blocked: i128, due: &Value, today: Option<Date>) -> R<String> {
    let mut bits = Vec::new();
    if done + todo + blocked > 0 {
        bits.push(format!("남은 일 {}", todo + blocked));
        bits.push(format!("완료 {done}"));
    }
    if let (true, Some(today)) = (truthy(due), today) {
        let left = Date::of(&slice(s_of(due)?, 0, 10))?.since(today);
        bits.push(match left {
            0 => "오늘 마감".to_owned(),
            n if n > 0 => format!("마감까지 {n}일"),
            n => format!("마감 {}일 지남", -n),
        });
    }
    if bits.is_empty() {
        return Ok(String::new());
    }
    let bad = if blocked > 0 { format!(r#" <span class="mapbad">막힘 {blocked}</span>"#) } else { String::new() };
    let bar = if done + todo + blocked > 0 { share_bar(done, todo, blocked) } else { String::new() };
    Ok(format!(r#"<p class="pprog">{bar}<span>{}{bad}</span></p>"#, e(&bits.join(" | "))))
}

/// 프로젝트 줄 하나를 링크 줄로. 번호 없는 「프로젝트 없음」 줄은 인박스로 간다(`project_a` 와 같다).
fn linked_row(r: &Value, base: &str, tail: &str, meta: &str, class: &str) -> R<String> {
    let id = get(r, "id")?;
    let (key, href, name) = if matches!(id, Value::Null) {
        ("inbox".to_owned(), "/inbox".to_owned(), INBOX.to_owned())
    } else {
        (str_of(id), format!("{base}{}", str_of(id)), s_of(at(r, "name")?)?.to_owned())
    };
    Ok(lrow(&format!("p:{key}"), Some(&href), &format!("{}{tail}", e(&name)), meta, class))
}

fn project_li(r: &Value) -> R<String> {
    project_li_as(r, "", "")
}

/// 목록 줄(줄 전체가 링크, `.lrows`). `class` 는 줄의 클래스(영역 탭의 작은 영역 `sub`), `tail` 은 이름 옆에 붙일 글(이스케이프를 마친 것).
fn project_li_as(r: &Value, class: &str, tail: &str) -> R<String> {
    let mut counts = Vec::new();
    for s in TASK_STATUSES {
        let n = at(r, s)?;
        if truthy(n) {
            counts.push(format!("{} {}", cli::status_word(s).unwrap_or(s), str_of(n)));
        }
    }
    // 캔버스 조감도와 같은 막대를 쓴다. 진한 쪽이 완료다
    let (done, todo, blocked) = (int_get(r, "done", 0)?, int_get(r, "todo", 0)?, int_get(r, "blocked", 0)?);
    let share = if done + todo + blocked > 0 { share_bar(done, todo, blocked) } else { String::new() };
    let due = get(r, "due")?;
    if truthy(due) {
        counts.push(format!("마감 {}", cli::md(due)?));
    }
    let meta = if counts.is_empty() { String::new() } else { format!("{share}{}", e(&counts.join(" | "))) };
    linked_row(r, "/project/", tail, &meta, class)
}

/// 영역 탭의 줄: 큰 영역 밑에 그 작은 영역을 들여 세운다. 큰 영역이 목록에 없으면(보관 등) 작은 영역은 맨 위 줄처럼 선다.
fn area_lis(listed: &[Value]) -> R<Vec<String>> {
    let shown: Vec<String> =
        listed.iter().map(|r| get(r, "id")).collect::<R<Vec<_>>>()?.into_iter().filter(|id| truthy(id)).map(str_of).collect();
    let up = |r: &Value| -> R<Option<String>> {
        let p = get(r, "parent_id")?;
        Ok(if truthy(p) && shown.contains(&str_of(p)) { Some(str_of(p)) } else { None })
    };
    let mut out = Vec::new();
    for r in listed {
        if up(r)?.is_some() {
            continue;
        }
        out.push(project_li(r)?);
        let me = str_of(get(r, "id")?);
        for c in listed {
            if up(c)?.as_deref() == Some(me.as_str()) {
                out.push(project_li_as(c, "sub", "")?);
            }
        }
    }
    Ok(out)
}

/// 저장소 탭의 줄: 이름 옆에 영역 이름표(「큰 › 작은」, `/projects?labels=1` 의 area_path)를 단다.
fn repo_li(r: &Value) -> R<String> {
    let label = get(r, "area_path")?;
    // DB 이름표의 「›」는 화면에서 키보드 글자 「>」로 쓴다(keyboard_chars.rs)
    let tail = if truthy(label) {
        format!(r#" <small class="worg">{}</small>"#, e(&s_of(label)?.replace(" \u{203a} ", " > ")))
    } else {
        String::new()
    };
    project_li_as(r, "", &tail)
}

/// 그 프로젝트의 마지막 기록 날(KST). 옛 API 라서 last_at 이 없거나 셀 기록이 없으면 None.
fn last_day(r: &Value) -> R<Option<Date>> {
    let stamp = get(r, "last_at")?;
    if truthy(stamp) { stamp_day(stamp).map(Some) } else { Ok(None) }
}

/// REVIEW_DAYS 동안 기록이 없는 프로젝트. /projects 가 계획중·진행중만 주므로 보류·완료·보관은 들지 않는다. 오래된 것부터.
/// 원고와 자료집은 메뉴 「원고」로만 들어가니 뺀다. 여기서 빼야 대시보드, 분류, 주간 리뷰가 같은 수를 센다.
pub fn review_rows(rows: &Value, today: Date) -> R<Vec<&Value>> {
    let mut stale = Vec::new();
    for r in items(rows)? {
        let book = [crate::edits::MS_BOOK, crate::edits::MS_SHELF].iter().any(|k| get(r, "type").is_ok_and(|t| is(t, k)));
        if !book && !matches!(get(r, "id")?, Value::Null) && last_day(r)?.is_some_and(|day| today.since(day) >= REVIEW_DAYS) {
            stale.push(r);
        }
    }
    sort_keyed(stale, |r| Ok((last_day(r)?, num(at(r, "id")?)?)))
}

pub(super) fn review_card(rows: &Value, today: Date) -> R<String> {
    let stale = review_rows(rows, today)?;
    if stale.is_empty() {
        return Ok(String::new());
    }
    let buttons: String =
        REVIEW_ACTS.iter().map(|(op, label)| format!(r#"<button type="button" data-rv="{op}">{label}</button>"#)).collect();
    let acts = format!(r#"<span class="rv">{buttons}</span>"#);
    let mut li = Vec::new();
    for r in &stale {
        let Some(day) = last_day(r)? else { return Err(crash("AttributeError: last_day")) };
        let badge = mark(&format!("마지막 기록 {} | {}일 전", md_day(day), today.since(day)));
        li.push(format!(r#"<li data-pid="{}"><span></span><span>{}</span>{badge}{acts}</li>"#, id_of(r, "id")?, project_a(r)?));
    }
    let hint = format!(r#"<p class="m">{REVIEW_DAYS}일 동안 기록이 없는 프로젝트예요.</p>"#);
    let inner = format!("{}{hint}{SAID}", log(&li, ""));
    Ok(card_opt("review", "검토할 프로젝트", stale.len(), &inner, Opt { anchor: "review", ..Opt::default() }))
}

/// `folded` 는 접힌 칸 이름이 이미 말하는 상태다. 그 상태와 「완료」는 배지를 달지 않는다.
fn shelved_li(r: &Value, again: &str, folded: &str) -> R<String> {
    let status = s_of(at(r, "status")?)?;
    let badge = if status == folded || status == "완료" { "<span></span>".to_owned() } else { mark(status) };
    Ok(format!(
        r#"<li data-pid="{}"><span></span><span>{}</span>{badge}<span class="rv"><button type="button" data-rv="resume">{again}</button></span></li>"#,
        id_of(r, "id")?,
        project_a(r)?,
    ))
}

/// 기본 목록에서 빠진 프로젝트(보류, 완료·보관)를 접어 두고 「다시 진행」으로 되돌린다. every 는 /projects?all=1.
/// 사람, 장소는 보관 하나만 있고 「다시 활성」이다(every 는 그 종류의 전체 목록).
fn shelved_folds(every: &Value, who: bool) -> R<String> {
    let mut out = String::new();
    let folds: &[(&str, &str, &[&str])] = if who { &WHO_SHELVED } else { &SHELVED };
    for (key, label, stages) in folds {
        let mut got = Vec::new();
        for r in items(every)? {
            let stage = get(r, "stage")?;
            if !matches!(get(r, "id")?, Value::Null) && stages.iter().any(|s| is(stage, s)) {
                got.push(shelved_li(r, if who { "다시 활성" } else { "다시 진행" }, stages[stages.len() - 1])?);
            }
        }
        if !got.is_empty() {
            out += &format!(r#"<details id="{key}"><summary>{label} {}</summary>{}</details>"#, got.len(), log(&got, ""));
        }
    }
    Ok(out)
}

/// 만들기 칸. 종류는 지금 탭이 정하고, 만들면 그 페이지로 간다. 틀(`ty`)이 있으면 그 틀로 만든다(/write 의 「원고」는 원고 화면으로 간다, edit.js).
#[cfg(feature = "manuscript")]
pub(super) fn pnew_form(kind: &str, word: &str, ty: &str) -> String {
    pnew_form_under(kind, word, ty, "")
}

/// `under` 는 이름 칸 뒤에 둘 고르는 칸(영역 탭의 큰 영역, 이스케이프를 마친 글)이다.
fn pnew_form_under(kind: &str, word: &str, ty: &str, under: &str) -> String {
    let ty = if ty.is_empty() { String::new() } else { format!(r#" data-type="{}""#, e(ty)) };
    format!(
        r#"<form class="pnew fields" data-kind="{kind}"{ty}><input type="text" name="pname" maxlength="200" placeholder="새 {word} 이름" aria-label="새 {word} 이름">{under}<button class="pri">{word} 만들기</button>{SAID}</form>"#
    )
}

/// 영역 탭 만들기 줄의 큰 영역 고르기. 기본은 「큰 영역 없음」, 후보는 부모가 없는 영역이다.
fn parent_select(listed: &[Value]) -> R<String> {
    let mut options = String::from(r#"<option value="">큰 영역 없음</option>"#);
    for r in listed {
        let id = get(r, "id")?;
        if !matches!(id, Value::Null) && !truthy(get(r, "parent_id")?) {
            options += &format!(r#"<option value="{}">{}</option>"#, str_of(id), es(r, "name")?);
        }
    }
    Ok(format!(r#"<select name="parent" aria-label="큰 영역">{options}</select>"#))
}

/// 프로젝트 페이지 「정보」의 「고치기」. 바꾼 칸만 보낸다. 상태는 그 틀의 상태(틀이 없으면 공통 단계).
/// `who` 면 요약 대신 틀 칸 「메모」를 고친다. `orgs` 가 있으면(사람) 「소속」 고르기 칸을 더한다. 값은 행 번호, 빈 값은 소속 없음이다.
pub fn pedit_form_at(p: &Value, statuses: &[String], who: bool, orgs: Option<&[(String, String)]>) -> R<String> {
    let status = s_of(at(p, "status")?)?;
    let options: IndexSet<&str> = statuses.iter().map(String::as_str).chain([status]).collect();
    let pick: String =
        options.iter().map(|v| format!("<option{}>{}</option>", if *v == status { " selected" } else { "" }, e(v))).collect();
    let stage = get(p, "stage")?;
    let tail = if !who && truthy(stage) && !is(stage, status) { format!(" ({})", str_of(at(p, "stage")?)) } else { String::new() };
    let name = s_of(at(p, "name")?)?;
    let due = at(p, "due")?;
    // 사람, 장소의 메모는 틀 칸 「메모」다(봇도 같은 칸에 쓴다). 프로젝트는 요약(본문)이다
    let summary = if who {
        let props = get(p, "props")?;
        let memo = match if truthy(props) { cli::get_key(props, MEMO)? } else { None } {
            Some(Value::Str(m)) => m.clone(),
            _ => String::new(),
        };
        format!(r#"<label>{MEMO} {}<textarea name="memo" rows="3" maxlength="2000" hidden>{}</textarea></label>"#, val(&memo), e(&memo))
    } else if truthy(get(p, "summary_cut")?) {
        format!(
            r#"<label>요약 <span class="body">{}</span></label><p class="m">{}</p>"#,
            e(s_of(&cli::marked(p, "summary")?)?),
            e(LONG_BODY)
        )
    } else {
        let text = text_or(at(p, "summary")?, "")?;
        format!(r#"<label>요약 {}<textarea name="summary" rows="3" maxlength="2000" hidden>{}</textarea></label>"#, val(&text), e(&text))
    };
    let org = match orgs {
        Some(list) => {
            let props = get(p, "props")?;
            let now = if truthy(props) { cli::get_key(props, ORG)?.map(str_of).unwrap_or_default() } else { String::new() };
            let shown = list.iter().find(|(id, _)| *id == now).map_or("", |(_, n)| n.as_str());
            let pick: String = std::iter::once((String::new(), "(없음)".to_owned()))
                .chain(list.iter().cloned())
                .map(|(id, n)| format!(r#"<option value="{id}"{}>{}</option>"#, if id == now { " selected" } else { "" }, e(&n)))
                .collect();
            format!(r#"<label>{ORG} {}<select name="org" hidden>{pick}</select></label>"#, val(shown))
        }
        None => String::new(),
    };
    // 서랍은 마감이 없고 저장소의 프로젝트도 못 된다(`core.repo_project_pick`). 상태 칸은 남긴다(보관하는 길이다)
    let drawer = is(get(p, "subkind")?, "drawer");
    // 저장소 세션(시작 안내, 작업판)이 이 프로젝트를 고르게 하는 칸. 사람, 장소에는 없다
    let repos = if who || drawer {
        String::new()
    } else {
        let props = get(p, "props")?;
        let now = match if truthy(props) { cli::get_key(props, REPOS)? } else { None } {
            Some(Value::List(l)) => l.iter().map(str_of).collect::<Vec<_>>().join(", "),
            _ => String::new(),
        };
        format!(
            r#"<label>{REPOS} {}<input type="text" name="repos" maxlength="500" placeholder="owner/name, 쉼표로 여러 개" value="{}" hidden></label>"#,
            val(&now),
            e(&now)
        )
    };
    let rows = field_rows(vec![
        format!(r#"<label>상태 {}<select name="status" hidden>{pick}</select></label>"#, val(&format!("{status}{tail}"))),
        if drawer { String::new() } else { format!("<label>마감 {}{}</label>", val(&day_val(due)?), clearable("due", due)?) },
        org,
        repos,
        summary,
    ]);
    Ok(format!(
        r#"<form class="pedit fields" data-id="{}" data-version="{}"><label class="ttl" hidden>이름 {}<input type="text" name="pname" maxlength="200" value="{}" hidden></label>{rows}{SAID}</form>"#,
        id_of(p, "id")?,
        id_of(p, "version")?,
        val(name),
        e(name),
    ))
}

pub fn statuses_of(p: &Value, types: &Value) -> R<Vec<String>> {
    let want = get(p, "type")?;
    for t in items(types)? {
        if get(t, "name")? == want {
            let got = get(t, "statuses")?;
            let list: Vec<String> =
                if truthy(got) { items(got)?.iter().map(|s| Ok(s_of(at(s, "value")?)?.to_owned())).collect::<R<_>>()? } else { Vec::new() };
            return Ok(if list.is_empty() { STAGES.map(str::to_owned).to_vec() } else { list });
        }
    }
    Ok(STAGES.map(str::to_owned).to_vec())
}

/// /projects. 프로젝트, 영역, 거래처, 저장소를 탭으로 나누고 탭마다 그 종류를 만든다. 모르는 종류는 프로젝트 탭이다.
pub fn projects_page(rows: &Value, today: Date, every: &Value, kind: &str) -> R<String> {
    let (kind, word) = SUBKINDS.into_iter().find(|(k, _)| *k == kind).unwrap_or(SUBKINDS[0]);
    let listed = |k: &str| -> R<&[Value]> {
        let got = get(rows, k)?; // 사람, 장소(088)를 모르는 옛 답에는 그 칸이 없다
        if truthy(got) { items(got) } else { Ok(&[]) }
    };
    let count = |k: &str| -> R<usize> { Ok(listed(k)?.iter().filter(|r| !matches!(get(r, "id"), Ok(Value::Null))).count()) };
    let mut tabs = String::new();
    for (k, w) in SUBKINDS {
        let n = count(k)?;
        let href = if k == "project" { "/projects".to_owned() } else { format!("/projects?kind={k}") };
        tabs += &format!(r#"<a href="{href}"{}>{w} {n}</a>"#, if k == kind { r#" class="on""# } else { "" });
    }
    let who = WHO_KINDS.contains(&kind);
    let li = match kind {
        _ if who => who_rows(rows, listed(kind)?)?,
        "area" => area_lis(listed(kind)?)?,
        "repo" => listed(kind)?.iter().map(repo_li).collect::<R<Vec<_>>>()?,
        _ => listed(kind)?.iter().map(project_li).collect::<R<Vec<_>>>()?,
    };
    let (review, rest) = if kind == "project" || who {
        let review = if who { String::new() } else { review_card(at(rows, kind)?, today)? };
        (review, format!("{}{}", shelved_folds(every, who)?, if truthy(every) { SAID } else { "" }))
    } else {
        (String::new(), String::new())
    };
    let keys = if li.iter().any(|row| row.contains(r#"<svg class="mapbar""#)) {
        format!(r#"<p class="devlegend m">{SHARE_KEYS}</p>"#)
    } else {
        String::new()
    };
    let list = if li.is_empty() {
        r#"<p class="m">아직 없어요</p>"#.to_owned()
    } else {
        format!(r#"<ul class="lrows">{}</ul>"#, li.concat())
    };
    let under = if kind == "area" { parent_select(listed(kind)?)? } else { String::new() };
    let body = format!("{}{list}{keys}{rest}", pnew_form_under(kind, word, "", &under));
    Ok(page_head(KINDS_PAGE, "")
        + &format!(r#"<div class="seg kinds">{tabs}</div><div class="sheet">{review}{}</div>"#, bare("project", &body)))
}

/// 사람, 장소 탭의 줄: 이름, 그 아래 소속, 열린 일 수, 마지막으로 이어진 날. 최근에 이어진 것이 위다.
fn who_rows(rows: &Value, listed: &[Value]) -> R<Vec<String>> {
    let named = named_rows(rows)?;
    let mut got: Vec<&Value> = listed.iter().filter(|r| !matches!(get(r, "id"), Ok(Value::Null))).collect();
    got = sort_keyed(got, |r| Ok((std::cmp::Reverse(last_day(r)?), s_of(at(r, "name")?)?.to_owned())))?;
    let mut out = Vec::new();
    for r in got {
        let open = int_get(r, "todo", 0)? + int_get(r, "blocked", 0)?;
        let mut meta = Vec::new();
        if let Some(o) = org_of(r, &named)? {
            meta.push(o.to_owned());
        }
        if open > 0 {
            meta.push(format!("열린 일 {open}"));
        }
        if let Some(d) = last_day(r)? {
            meta.push(md_day(d));
        }
        out.push(linked_row(r, "/project/", "", &e(&meta.join(" | ")), "")?);
    }
    Ok(out)
}

/// /projects?subkinds= 의 모든 줄을 id 로 찾는 표(사람의 소속 이름을 찾는다).
fn named_rows(rows: &Value) -> R<IndexMap<String, String>> {
    let mut out = IndexMap::new();
    if let Value::Dict(d) = rows {
        for list in d.values() {
            if !truthy(list) {
                continue;
            }
            for r in items(list)? {
                if !matches!(get(r, "id")?, Value::Null) {
                    out.insert(str_of(at(r, "id")?), s_of(at(r, "name")?)?.to_owned());
                }
            }
        }
    }
    Ok(out)
}

/// 사람의 소속(틀 칸 「소속」, 행 번호) 이름. 없거나 목록에 없는 행이면 None.
fn org_of<'a>(r: &Value, named: &'a IndexMap<String, String>) -> R<Option<&'a str>> {
    let props = get(r, "props")?;
    if !truthy(props) {
        return Ok(None);
    }
    Ok(cli::get_key(props, ORG)?.and_then(|v| named.get(&str_of(v))).map(String::as_str))
}

fn canvas_row(p: &Value) -> R<String> {
    let busy = num(at(p, "todo")?)? + num(at(p, "blocked")?)?;
    let count = if busy != 0 { format!("남은 일 {busy}") } else { String::new() };
    linked_row(p, "/canvas/", "", &count, "")
}

/// 완료, 남은 일, 막힘의 비율을 한 줄로 그린 막대. 캔버스 조감도, 분류 목록, 프로젝트 머리가 같이 쓴다.
/// 숫자는 옆 글자에 있어 막대는 읽어 주지 않는다. 셋 다 0 이면 빈 바탕만 남는다.
fn share_bar(done: i128, todo: i128, blocked: i128) -> String {
    let total = done + todo + blocked;
    let (mut x, mut segs) = (0, String::new());
    for (class, n) in [("d", done), ("o", todo), ("x", blocked)] {
        if n > 0 {
            let w = (n * 100 / total).max(1);
            segs += &format!(r#"<rect class="{class}" x="{x}" width="{w}" height="4"/>"#);
            x += w;
        }
    }
    format!(
        r#"<svg class="mapbar" viewBox="0 0 100 4" preserveAspectRatio="none" aria-hidden="true"><rect class="t" width="100" height="4"/>{segs}</svg>"#
    )
}

/// 막대 색의 뜻. 막대가 있는 화면 아래에 한 번 적는다.
const SHARE_KEYS: &str = r#"<span class="mapkey d">완료</span><span class="mapkey o">남은 일</span><span class="mapkey x">막힘</span>"#;

/// 조감도의 칸 하나. 막대는 완료, 남은 일, 막힘의 비율이다. 수는 영역 페이지처럼 「남은 일」(막힘 포함)이다.
/// `up` 은 작은 영역 칸의 큰 영역 이름이다. 이름 앞에 흐리게 「큰 > 」을 붙인다.
fn map_tile(p: &Value, up: Option<&str>) -> R<String> {
    let (done, todo, blocked) = (int_get(p, "done", 0)?, int_get(p, "todo", 0)?, int_get(p, "blocked", 0)?);
    let total = done + todo + blocked;
    let bar = share_bar(done, todo, blocked);
    let mut lead = Vec::new();
    for (key, word) in [("stage", ""), ("due", "마감 ")] {
        let v = get(p, key)?;
        if truthy(v) {
            lead.push(format!("{word}{}", if key == "due" { cli::md(v)? } else { e(s_of(v)?) }));
        }
    }
    let mut counts = Vec::new();
    for (word, n) in [("남은 일", todo + blocked), ("완료", done)] {
        if n > 0 {
            counts.push(format!("{word} {n}"));
        }
    }
    let bad = if blocked > 0 { format!(r#" <span class="mapbad">막힘 {blocked}</span>"#) } else { String::new() };
    Ok(format!(
        r#"<a class="maptile{}" href="/canvas/{}"><b>{}{}{bad}</b><small>{}</small>{bar}<small>{}</small></a>"#,
        if total == 0 { " none" } else { "" },
        str_of(at(p, "id")?),
        up.map_or_else(String::new, |u| format!(r#"<span class="m">{} &gt; </span>"#, e(u))),
        es(p, "name")?,
        lead.join(" | "),
        if counts.is_empty() { "아직 비어 있음".to_owned() } else { counts.join(" | ") },
    ))
}

/// 조감도 칸 하나와 그 칸의 큰 영역 이름(작은 영역일 때).
type Tile<'a> = (&'a Value, Option<String>);

/// 캔버스 첫 화면. 영역과 프로젝트는 한 장의 조감도로 펴고, 많은 거래처와 저장소는 접어 둔다. 할 일 있는 곳이 먼저다.
/// 완료·보관은 /projects 가 안 주므로 저절로 빠진다.
pub fn canvas_picker(groups: &Value) -> R<String> {
    let sorted = |key: &str| -> R<Vec<&Value>> {
        let mut got = Vec::new();
        for p in items(at(groups, key)?)? {
            if !matches!(at(p, "id")?, Value::Null) {
                got.push(p);
            }
        }
        sort_keyed(got, |p| Ok((-(num(at(p, "todo")?)? + num(at(p, "blocked")?)?), s_of(at(p, "name")?)?.to_owned())))
    };
    // 영역은 영역 탭처럼 큰 영역 밑에 작은 영역을 묶는다. 묶음마다 새 줄에서 시작한다(2026-12-18).
    // 큰 영역이 목록에 없으면(보관, 저장소만 든 영역) 작은 영역은 따로 한 묶음이 된다
    let groups_of = |key: &str| -> R<Vec<Vec<Tile<'_>>>> {
        let rows = sorted(key)?;
        if key != "area" {
            return Ok(if rows.is_empty() { Vec::new() } else { vec![rows.into_iter().map(|p| (p, None)).collect()] });
        }
        let mut names = IndexMap::new();
        for p in &rows {
            names.insert(str_of(at(p, "id")?), s_of(at(p, "name")?)?.to_owned());
        }
        let up_of = |p: &Value| -> R<Option<String>> {
            let up = get(p, "parent_id")?;
            Ok(if truthy(up) { names.get(&str_of(up)).cloned() } else { None })
        };
        let mut out: Vec<Vec<Tile<'_>>> = Vec::new();
        for p in &rows {
            if up_of(p)?.is_some() {
                continue;
            }
            let mut g = vec![(*p, None)];
            for c in &rows {
                if truthy(get(c, "parent_id")?) && str_of(get(c, "parent_id")?) == str_of(at(p, "id")?) {
                    g.push((*c, up_of(c)?));
                }
            }
            out.push(g);
        }
        Ok(out)
    };
    let map = |key: &str, title: &str| -> R<String> {
        let mut n = 0;
        let mut body = String::new();
        for g in groups_of(key)? {
            n += g.len();
            let tiles = g.iter().map(|(p, up)| map_tile(p, up.as_deref())).collect::<R<Vec<_>>>()?;
            body += &format!(r#"<div class="map">{}</div>"#, tiles.concat());
        }
        if n == 0 {
            body = log(&[], "없어요");
        }
        Ok(card("project", title, n, &body))
    };
    let fold = |key: &str, title: &str| -> R<String> {
        let li = sorted(key)?.iter().map(|p| canvas_row(p)).collect::<R<Vec<_>>>()?;
        Ok(format!(
            r#"<section class="card"><details><summary>{title} <span class="m">{}곳</span></summary>{}</details></section>"#,
            li.len(),
            if li.is_empty() { r#"<p class="m">없어요</p>"#.to_owned() } else { format!(r#"<ul class="lrows">{}</ul>"#, li.concat()) }
        ))
    };
    Ok(format!(
        r#"{}<div class="sheet">{}{}{}{}</div><p class="devlegend m">{SHARE_KEYS}</p>"#,
        page_head(CANVAS, ""),
        map("area", "영역")?,
        map("project", "프로젝트")?,
        fold("client", "거래처")?,
        fold("repo", "저장소")?
    ))
}

/// 판(자유 배치) 탭의 사용법.
const BOARD_HELP: &str = "<ol><li><b>위는 생각 공간, 아래는 프로젝트 줄이에요.</b> 이 캔버스의 메모와 할 일은 생각 공간에, 하위 프로젝트의 할 일은 그 프로젝트 줄에 있어요.</li><li><b>카드를 끌면</b> 위치가 저장돼요. 다른 화면에서 추가한 할 일은 줄 끝에 붙어요.</li><li><b>빈 곳을 두 번 누르면</b> 메모나 할 일을 쓸 수 있어요.</li><li><b>할 일 카드의 체크 칸</b>을 누르면 완료돼요. 7일이 지나면 줄 왼쪽 '완료한 것'으로 접혀요.</li><li><b>카드를 다른 줄이나 생각 공간에 끌면</b> 그쪽으로 옮길 수 있어요. 왼쪽 인박스에 놓으면 인박스로 가요.</li><li>최근 바뀐 것이 없는 프로젝트는 아래 '나머지'에 접혀 있어요.</li><li><b>카드 가장자리의 파란 점</b>을 끌어 다른 카드나 줄에 놓으면 연결돼요.</li><li><b>카드를 누르면</b> 본문을 보고 수정할 수 있어요. Cmd+Z로 되돌려요.</li><li><b>아이패드, 폰:</b> 카드를 길게 눌러 옮기고, 두 손가락으로 확대하거나 축소해요. 카드를 선택하면 연결 점이 나와요.</li></ol>";

/// 판 하나의 뼈대. 그리는 일은 static/canvas.js 가 하고, 처음 그릴 자료는 페이지에 실어 보낸다.
pub fn canvas_page(data: &Value) -> R<String> {
    let r = at(at(data, "board")?, "root")?;
    let blob = json::dumps(data, false, false).replace('<', "\\u003c");
    let parent = get(r, "parent")?;
    let up = if truthy(parent) {
        format!(r#" | <a href="/canvas/{}">{}</a>"#, str_of(at(parent, "id")?), es(parent, "name")?)
    } else {
        String::new()
    };
    let id = str_of(at(r, "id")?);
    let help = BOARD_HELP;
    Ok(format!(
        r##"<div class="cv" id="cv"><aside class="cvlib" id="cvlib"><p class="cvup"><a href="/canvas">{}캔버스 선택</a>{up}</p><h1>{}</h1><p class="cvup"><a href="/project/{id}">{}</a></p><input id="cvq" type="search" placeholder="검색해서 캔버스에 놓기" aria-label="검색해서 캔버스에 놓기"><div id="cvfound"></div><div id="cvrows"></div></aside><section id="cvboard" tabindex="-1" aria-label="캔버스"><div id="cvworld"><svg id="cvarrows" aria-hidden="true"><defs><marker id="cvhead" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z"/></marker></defs><g id="cvpaths"></g></svg></div><div id="cvnewbox" hidden><div class="cvnewkind"><button type="button" data-newkind="note" aria-pressed="true">메모</button><button type="button" data-newkind="task" aria-pressed="false">할 일</button><input id="cvnewday" type="date" aria-label="날짜" hidden></div><input id="cvnew" placeholder="제목" aria-label="새 메모나 할 일"><small id="cvnewto"></small></div><div class="cvzoom"><button type="button" id="cvzo" aria-label="줄이기">{}</button><span id="cvzv"></span><button type="button" id="cvzi" aria-label="키우기">{}</button><button type="button" id="cvzf">전체 보기</button></div><div class="cvzoom cvask"><button type="button" id="cvhelpbtn" popovertarget="cvhelp" aria-label="사용법">{}</button></div></section><aside class="cvside" id="cvside" aria-label="수정" hidden><button type="button" class="cvclose" data-do="close" aria-label="닫기">{}</button><div id="cvpane"></div></aside><div class="cvhelp" id="cvhelp" popover><div class="ph">사용법</div>{help}</div><div id="cvghost" hidden></div><div id="cvtoast" role="status" hidden></div><datalist id="cvnames"></datalist></div><script type="application/json" id="cvdata">{blob}</script>"##,
        icon("chevron-left"),
        es(r, "name")?,
        go_label("프로젝트 페이지 >"),
        icon("minus"),
        icon("plus"),
        icon("circle-help"),
        icon("x")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_row_shows_share_bar_and_due() {
        let row = json::loads(r#"{"id": 2, "name": "가계 부", "todo": 2, "blocked": 1, "done": 1, "cancelled": 5, "due": "2026-12-20"}"#)
            .unwrap();
        let li = project_li(&row).unwrap();
        let want = format!(r#"<small>{}할 일 2 | 막힘 1 | 완료 1 | 취소 5 | 마감 12/20</small>"#, share_bar(1, 2, 1));
        assert!(li.contains(&want), "{li}");
        assert!(
            share_bar(1, 2, 1).contains(r#"<rect class="d" x="0" width="25" height="4"/><rect class="o" x="25" width="50" height="4"/>"#)
        );
        let empty = json::loads(r#"{"id": 3, "name": "빈 곳", "todo": 0, "blocked": 0, "done": 0, "cancelled": 0}"#).unwrap();
        assert!(!project_li(&empty).unwrap().contains("mapbar"), "할 일이 없으면 막대도 없다");
    }

    #[test]
    fn progress_line_counts_days_to_due() {
        let day = |s: &str| Some(Date::of(s).unwrap());
        let line = progress_line(9, 10, 1, &Value::str("2026-12-20"), day("2026-12-04")).unwrap();
        assert!(line.starts_with(r#"<p class="pprog"><svg class="mapbar""#), "{line}");
        assert!(line.ends_with(r#"<span>남은 일 11 | 완료 9 | 마감까지 16일 <span class="mapbad">막힘 1</span></span></p>"#), "{line}");
        let late = progress_line(0, 0, 0, &Value::str("2026-12-01"), day("2026-12-04")).unwrap();
        assert_eq!(late, r#"<p class="pprog"><span>마감 3일 지남</span></p>"#);
        assert!(progress_line(0, 1, 0, &Value::str("2026-12-04"), day("2026-12-04")).unwrap().contains("오늘 마감"));
        assert_eq!(progress_line(0, 0, 0, &Value::Null, day("2026-12-04")).unwrap(), "");
    }
}
