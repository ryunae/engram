//! 노트, 회고, 태그 페이지.

use super::*;

/// 목록은 이만큼씩 끊어 보이고 「더 보기」로 이만큼 더 연다(폰에서 한 화면이 수만 px 로 길어지지 않게).
pub const PAGE_ROWS: usize = 50;
/// API 가 한 번에 주는 노트 수의 끝(limit 상한). 이보다 많이 펼 때는 offset 으로 나눠 받는다.
pub const NOTES_CHUNK: usize = 200;
/// 노트 목록이 한 화면에 펼 수 있는 끝. 넘는 것은 검색이나 태그로 좁혀 본다.
pub const NOTES_MAX: usize = 1000;
/// 검색이 한 화면에 펼 수 있는 끝. API 는 한 번에 `NOTES_CHUNK` 개까지 주므로 그 뒤는 offset 으로 이어 받는다.
pub const SEARCH_MAX: usize = 1000;
/// 검색을 거르는 종류(쿼리 `k`)와 화면에 적는 말.
pub const SEARCH_KINDS: [(&str, &str); 3] = [("task", "할 일"), ("event", "일정"), ("note", "노트")];
/// 노트 목록 정렬(쿼리 `sort`)과 화면에 적는 말. 맨 앞이 기본(남긴 때)이고 주소에 싣지 않는다.
pub const NOTE_SORTS: [(&str, &str); 4] = [("made", "만든 순"), ("edited", "최근 고친 순"), ("title", "제목순"), ("links", "연결 많은 순")];
/// 쓴 사람 고르기(쿼리 `who`)와 화면에 적는 말. 맨 앞이 기본(내 글: 남긴 이름표가 소유자)이고 주소에 싣지 않는다.
/// `bot` 은 소유자가 아닌 이름표 전부, `all` 은 거르지 않는다.
pub const NOTE_WHO: [(&str, &str); 3] = [("", "내 글"), ("bot", "봇 글"), ("all", "전체")];
const NOTE_TOP_TAGS: usize = 12; // 위에 펼칠 태그 수
const NOTE_MORE_MIN: i128 = 5; // 접은 쪽에 넣을 최소 사용 횟수
const TAG_WORK: [(&str, &str); 4] = [("merge", "합치기"), ("rename", "이름 바꾸기"), ("delete", "지우기"), ("add", "선택해서 추가")];

pub fn notes_href(tags: &[&str], q: Option<&str>) -> String {
    let mut pairs: Vec<(&str, &str)> = tags.iter().map(|t| ("tag", *t)).collect();
    if let Some(q) = q.filter(|q| !q.is_empty()) {
        pairs.push(("q", q));
    }
    let qs = engram_core::py::urlencode(&pairs);
    if qs.is_empty() { "/notes".to_owned() } else { format!("/notes?{qs}") }
}

/// 「확인 필요 N」 이 가는 곳. 확인 필요 노트는 봇이 남긴 것이 많아, 기본(내 글)이 아니라 쓴 사람 전체로 연다(센 수와 목록이 맞게).
pub(super) fn triage_href() -> String {
    notes_href(&[TRIAGE_TAG], None) + "&who=all"
}

pub(super) fn found_li(it: &Value, owner: &Value) -> R<String> {
    note_li(it, owner, None, "", false, "")
}

/// 「12/14」. `year`(올해)를 주고 그해가 아니면 「2025/12/14」.
fn md_y(day: &str, year: Option<&str>) -> R<String> {
    let md = cli::md(&Value::str(day))?;
    Ok(match (day.split_once('-'), year) {
        (Some((y, _)), Some(now)) if y != now => format!("{y}/{md}"),
        _ => md,
    })
}

/// 노트 목록 한 줄. `year`(올해)를 주면 그해가 아닌 날짜에 연도를 붙인다.
/// 정렬에 쓴 값(연결 수 `links`, 고친 때 `edited_at`)이 줄에 실려 오면 같이 적는다.
/// `from` 은 노트 링크에 붙일 「어느 목록에서 열었나」(`in_of`)다. 비면 링크는 맨 모양이고(찾기·회고), 노트 화면은 그 노트가 사는 곳의 목록을 보인다.
/// `cur` 는 지금 열린 노트의 줄이다(노트 한 장 화면의 목록 칸, `note_side`). `extra` 는 줄에 붙일 클래스다.
fn note_li(it: &Value, owner: &Value, year: Option<&str>, from: &str, cur: bool, extra: &str) -> R<String> {
    let tags = at(it, "tags")?;
    let kind = note_kind(tags)?;
    let day = at(it, "day")?;
    let first = if truthy(day) { md_y(s_of(day)?, year)? } else { "날짜 없음".to_owned() };
    let name = who_of(it, "created_by", "said_by", owner)?;
    let mut meta = format!("{first} | {}", s_of(&name)?);
    if let n @ Value::Int(_) = get(it, "links")? {
        meta += &format!(" | 연결 {}", str_of(n));
    }
    if let Value::Str(t) = get(it, "edited_at")?
        && let Some(d) = t.get(..10)
    {
        meta += &format!(" | 고침 {}", md_y(d, year)?);
    }
    let excerpt = ex_span(it)?;
    let others = tag_spans(items(tags)?.iter().filter(|t| !is(t, &kind)), by_bot(it, owner)?)?;
    let a = format!(
        r#"<a href="/item/{}{}{}"{}>{}</a>"#,
        str_of(at(it, "id")?),
        if from.is_empty() { "" } else { "?" },
        e(from),
        if cur { r#" aria-current="true""# } else { "" },
        es(it, "title")?
    );
    bujo_li(None, &format!("{a}{others}{excerpt}"), &mark(&meta), &typ(&kind), "", &Value::Null, extra)
}

/// 노트 링크에 싣는 「어느 목록에서 열었나」(노트 1-2). `cond` 는 그 목록의 조건(`/notes` 주소에 실린 값들, 줄 수 `n` 은 뺀다)이고 값마다 `in=이름:값` 이다:
/// `/notes?tag=메모&who=bot` 의 줄은 `/item/7?in=tag:메모&in=who:bot`. 노트 한 장 화면이 그것으로 같은 목록을 다시 읽는다. 새로 고치거나 주소를 넘겨도 같은 목록이다.
/// 조건이 없는 기본 목록은 `in=all` 이다(노트 1-4). `in` 이 아예 없는 주소(찾기·본문 링크·연결로 연 노트)와 갈라, 그쪽은 그 노트가 사는 곳의 목록을 보이려는 것이다.
fn in_of(cond: &[(&str, &str)]) -> String {
    if cond.is_empty() {
        return "in=all".to_owned();
    }
    let each: Vec<String> = cond.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    engram_core::py::urlencode(&each.iter().map(|x| ("in", x.as_str())).collect::<Vec<_>>())
}

/// 노트가 사는 곳(2026-12-20, 노트 1-4)을 바깥에서 안으로 적은 길: 큰 영역, 작은 영역, 프로젝트. 줄은 (나무 가지의 조건 이름, id, 이름)이다.
/// 프로젝트에 살면 그 프로젝트가 붙은 영역이 앞에 서고, 프로젝트가 없으면 노트에 바로 붙인 영역이다. 프로젝트 칸이 영역을 가리키면 그 영역이 사는 곳이다
/// (나무가 영역 가지로 센다). 영역이 여럿이면 작은 영역을 먼저 쓴다. 어디에도 없으면 빈 길이다(나무의 「정리 안 됨」).
fn home_path(it: &Value) -> R<Vec<(&'static str, String, String)>> {
    let areas: &[Value] = match get(it, "areas")? {
        Value::List(l) => l,
        _ => &[],
    };
    let pid = get(it, "project_id")?;
    let lives = truthy(pid) && !areas.iter().any(|a| get(a, "id").is_ok_and(|x| same(x, pid)));
    // 프로젝트에서 따라온 영역은 `via` 에 그 프로젝트 이름이 있다(`core.areas_of`)
    let mine: Vec<&Value> = areas.iter().filter(|a| get(a, "via").is_ok_and(truthy) == lives).collect();
    let mut path = Vec::new();
    if let Some(a) = mine.iter().find(|a| get(a, "parent").is_ok_and(truthy)).or(mine.first()) {
        let up = get(a, "parent")?;
        if truthy(up) {
            path.push(("area", str_of(at(up, "id")?), str_or(at(up, "name")?)));
        }
        path.push(("area", str_of(at(a, "id")?), str_or(at(a, "name")?)));
    }
    if lives {
        path.push(("project", str_of(pid), str_or(get(it, "project")?)));
    }
    Ok(path)
}

/// 노트가 사는 곳의 목록 조건: 나무 가지 하나(`project`·`area`, 정리 안 됐으면 `project` 0)와, 봇이 남긴 노트면 `who=bot`
/// (기본 목록은 내 글이라 그래야 그 노트가 목록에 보인다). 맨 앞 줄이 나무에서 표시할 가지다.
pub fn note_home(it: &Value, owner: &Value) -> R<Vec<(&'static str, String)>> {
    let mut home = vec![home_path(it)?.pop().map_or(("project", "0".to_owned()), |(k, id, _)| (k, id))];
    if by_bot(it, owner)? {
        home.push(("who", "bot".to_owned()));
    }
    Ok(home)
}

/// 본문 위 빵부스러기(노트 1-4): 「큰 영역 > 작은 영역 > 프로젝트」. 칸마다 누르면 그 가지의 목록(`/notes`)으로 간다.
pub(super) fn crumb(it: &Value, owner: &Value) -> R<String> {
    let who = if by_bot(it, owner)? { "&amp;who=bot" } else { "" };
    let mut path = home_path(it)?;
    if path.is_empty() {
        path.push(("project", "0".to_owned(), "정리 안 됨".to_owned()));
    }
    let links: Vec<String> = path.iter().map(|(k, id, name)| format!(r#"<a href="/notes?{k}={id}{who}">{}</a>"#, e(name))).collect();
    Ok(format!(r#"<div class="crumb" role="navigation" aria-label="사는 곳">{}</div>"#, links.join(r#"<span class="m">&gt;</span>"#)))
}

/// 목록의 이름(목록 칸 머리, 노트 1-4): 건 조건을 나무의 가지 이름으로 읽는다. 조건이 없으면 「전체」(쓴 사람이 봇이면 「봇이 쓴 글」)다.
/// 영역·프로젝트 이름은 나무 재료에서 찾는다. 나무에 없는 가지(그 쓴 사람의 노트가 없음)는 종류만 적는다.
fn list_name(tree: &Value, tags: &[String], q: Option<&str>, narrow: &[(&str, &str)], who: &str) -> String {
    let named = |rows: &str, id: &str| {
        let rows = get(tree, rows).ok().and_then(|r| items(r).ok())?;
        let row = rows.iter().find(|r| get(r, "id").is_ok_and(|x| str_of(x) == id))?;
        get(row, "name").ok().map(str_or)
    };
    let mut parts: Vec<String> = tags.to_vec();
    for (k, v) in narrow {
        match *k {
            "area" => parts.push(named("areas", v).unwrap_or_else(|| "영역".to_owned())),
            "project" if *v == "0" => parts.push("정리 안 됨".to_owned()),
            "project" => parts.push(named("projects", v).unwrap_or_else(|| "프로젝트".to_owned())),
            "type" => parts.push((*v).to_owned()),
            _ => {}
        }
    }
    if narrow.iter().any(|(k, _)| matches!(*k, "from" | "to")) {
        parts.push("기간".to_owned());
    }
    parts.extend(q.filter(|q| !q.is_empty()).map(|q| format!("찾기 '{q}'")));
    match (parts.is_empty(), who) {
        (false, _) => parts.join(", "),
        (true, "bot") => "봇이 쓴 글".to_owned(),
        _ => "전체".to_owned(),
    }
}

/// 정렬 고르기와 쓴 사람 고르기(접힌 칩 둘). `url(정렬, 쓴 사람과 거르기)` 가 칩마다 갈 주소를 만든다:
/// `/notes` 는 제 주소, 노트 한 장 화면의 목록 칸은 `in=` 을 바꾼 제 주소다(노트 1-4). `narrow` 는 쓴 사람을 뺀 거르기다.
/// 고른 정렬은 `/notes` 에서만 기기에 남는다(edit.js 가 data-sort 를 적어 둔다). 쓴 사람은 소유자 이름표를 모르면(설정에 없음) 가를 수 없어 그리지 않는다.
fn picks(
    sort: Option<&str>,
    searching: bool,
    who: &str,
    narrow: &[(&str, &str)],
    owner: &Value,
    url: impl Fn(Option<&str>, &[(&str, &str)]) -> String,
) -> (String, String) {
    let with = |w: &'static str| -> Vec<(&str, &str)> {
        (!w.is_empty()).then_some(("who", w)).into_iter().chain(narrow.iter().copied()).collect()
    };
    let at_who = NOTE_WHO.iter().position(|(k, _)| *k == who).unwrap_or(0);
    let now = with(NOTE_WHO[at_who].0);
    let label = |i: usize| if i == 0 && searching { "관련 순" } else { NOTE_SORTS[i].1 };
    let at_sort = NOTE_SORTS.iter().position(|(k, _)| Some(*k) == sort).unwrap_or(0);
    let sorts: String = (0..NOTE_SORTS.len())
        .map(|i| {
            let key = (i > 0).then_some(NOTE_SORTS[i].0);
            format!(
                r#"<a class="chip{}" data-sort="{}" href="{}">{}</a>"#,
                if i == at_sort { " on" } else { "" },
                key.unwrap_or(""),
                e(&url(key, &now)),
                label(i)
            )
        })
        .collect();
    let view = format!(
        r#"<details class="nsort"><summary class="chip">정렬: {}</summary><div class="nsorts">{sorts}</div></details>"#,
        label(at_sort)
    );
    if !truthy(owner) {
        return (view, String::new());
    }
    let chips: String = NOTE_WHO
        .iter()
        .enumerate()
        .map(|(i, (k, word))| {
            format!(r#"<a class="chip{}" href="{}">{word}</a>"#, if i == at_who { " on" } else { "" }, e(&url(sort, &with(k))))
        })
        .collect();
    let whose = format!(
        r#"<details class="nwho"><summary class="chip">쓴 사람: {}</summary><div class="nsorts">{chips}</div></details>"#,
        NOTE_WHO[at_who].1
    );
    (view, whose)
}

fn tag_of(tags: &[String]) -> Option<&str> {
    tags.iter().map(String::as_str).find(|t| NOTE_TYPES.contains(t))
}

/// 목록의 조건: `/notes` 주소에 싣는 값들(태그, 찾는 글, 정렬, 쓴 사람·거르기, 「이 가지만」). 줄 수 `n` 은 조건이 아니다.
fn cond<'a>(
    tags: &[&'a str],
    q: Option<&'a str>,
    sort: Option<&'a str>,
    look: &[(&'a str, &'a str)],
    root: Option<&'a str>,
) -> Vec<(&'a str, &'a str)> {
    let mut pairs: Vec<(&str, &str)> = tags.iter().map(|t| ("tag", *t)).collect();
    pairs.extend(q.filter(|q| !q.is_empty()).map(|q| ("q", q)));
    pairs.extend(sort.map(|s| ("sort", s)));
    pairs.extend(look);
    pairs.extend(root.map(|r| ("root", r)));
    pairs
}

/// 화면이 `data` 에 실어 준 것. 고른 정렬과 거르기는 링크마다 따라간다.
struct Shown<'a> {
    /// 정렬(기본이 아닐 때만)
    sort: Option<&'static str>,
    /// 올해
    year: Option<&'a str>,
    /// 주소에 실린 쓴 사람(`who`)과 거르기(`area`·`project`·`type`·`from`·`to`). 화면이 모양을 본 값만 싣는다
    look: Vec<(&'a str, &'a str)>,
    who: &'a str,
    /// `look` 에서 쓴 사람을 뺀 것
    narrow: Vec<(&'a str, &'a str)>,
    /// 「이 가지만 보기」(`root`)는 나무만 바꾼다. 목록은 그대로라 거르기로 세지 않고, 링크와 칸마다 들고 간다
    root: Option<&'a str>,
}

fn shown(data: &Value) -> R<Shown<'_>> {
    let sort = match get(data, "sort")? {
        Value::Str(s) => NOTE_SORTS[1..].iter().find(|(k, _)| k == s).map(|(k, _)| *k),
        _ => None,
    };
    let year = match get(data, "today")? {
        Value::Str(d) => d.get(..4),
        _ => None,
    };
    let look: Vec<(&str, &str)> = match get(data, "look")? {
        Value::Dict(d) => d.iter().map(|(k, v)| Ok((k.as_str(), s_of(v)?))).collect::<R<_>>()?,
        _ => Vec::new(),
    };
    let who = look.iter().find(|(k, _)| *k == "who").map_or("", |(_, v)| *v);
    let narrow = look.iter().copied().filter(|(k, _)| *k != "who").collect();
    let root = match get(data, "root")? {
        Value::Str(r) => Some(r.as_str()),
        _ => None,
    };
    Ok(Shown { sort, year, look, who, narrow, root })
}

/// 노트 한 장 화면이 `/notes` 와 같이 쓰는 왼쪽 틀(2026-12-20, 노트 1-3): `/notes` 의 나무와, 그 옆에 이 노트를 연 목록(`aside.nlist`).
/// `data` 는 `notes_page` 가 받는 것과 같은 모양이고(화면이 주소의 `in=이름:값` 을 `/notes` 조건으로 풀어 읽는다), `id` 는 지금 노트다.
/// 나무가 없으면(옛 API, 읽기 실패) 틀 없이 빈 글이다. 목록만 못 읽었으면 그 칸에는 머리만 선다.
/// 1200px 부터 보이고 그보다 좁으면 숨는다(page.css). 「목록」 단추로 접는 것은 edit.js 다.
///
/// 목록 칸(노트 1-4): 머리에 목록 이름과 수(누르면 그 목록의 `/notes`), 정렬·쓴 사람 고르기(이 노트 화면에 머문 채 `in=` 만 바뀐다),
/// 끝에 「더 보기」(`in=n:<줄 수>`, edit.js 가 다음 줄만 덧붙인다)가 선다. `it` 은 지금 노트다(버전 관리 화면은 없다).
/// `page` 는 이 틀이 선 화면의 주소다(`/item/<id>`, 편집기는 `/item/<id>/edit`·`/notes/new`). 정렬·쓴 사람·더 보기가 그 화면에 머문다.
/// 나무는 이 노트가 사는 가지를 표시하고, 노트가 읽은 줄 밖에 있으면(목록이 더 길 때만) 그 줄을 목록 끝에 따로 붙인다.
///
/// 좁은 화면(1200px 아래, 노트 1-7)에서는 나무가 숨고 목록 칸은 머리의 목록 이름 한 줄만 남아 「목록으로 돌아가기」 가 된다(page.css).
pub fn note_side(data: &Value, tags: &[String], q: Option<&str>, owner: &Value, id: &str, it: Option<&Value>, page: &str) -> R<String> {
    let Shown { sort, year, look, who, narrow, root } = shown(data)?;
    let searching = q.is_some_and(|q| !q.is_empty());
    let home = it.map(|it| note_home(it, owner)).transpose()?;
    let home = home.as_ref().and_then(|h| h.first()).map(|(k, v)| (*k, v.as_str()));
    let tree = get(data, "tree")?;
    let drawn = note_tree::note_tree(tree, &note_tree::Seen { tags, searching, narrow: &narrow, sort, who, root, home })?;
    if drawn.is_empty() {
        return Ok(drawn);
    }
    let all_tags: Vec<&str> = tags.iter().map(String::as_str).collect();
    let here = cond(&all_tags, q, sort, &look, root);
    let from = in_of(&here);
    let (mut rows, mut n, mut seen) = (String::new(), 0, false);
    if let Value::List(list) = get(data, "items")? {
        for row in list {
            let cur = str_of(at(row, "id")?) == id;
            rows += &note_li(row, owner, year, &from, cur, "")?;
            (n, seen) = (n + 1, seen || cur);
        }
    }
    let total = get(data, "total")?;
    let all = if truthy(total) { num(total)? } else { 0 };
    // 읽은 줄 밖의 지금 노트. 목록을 다 읽었는데 없으면 그 목록의 노트가 아니니(숨긴 노트, 그사이 바뀐 조건) 붙이지 않는다
    if let Some(it) = it.filter(|_| !seen && all > n as i128) {
        let row = Value::dict(
            ["id", "title", "tags", "day", "created_by", "said_by", "excerpt"].map(|k| (k, get(it, k).cloned().unwrap_or(Value::Null))),
        );
        rows += &note_li(&row, owner, year, &from, true, "out")?;
    }
    let to = |pairs: &[(&str, &str)], n: Option<usize>| {
        let n = n.map(|n| n.to_string());
        let mut pairs = pairs.to_vec();
        pairs.extend(n.as_deref().map(|n| ("n", n)));
        format!("{page}?{}", in_of(&pairs))
    };
    let (view, whose) = picks(sort, searching, who, &narrow, owner, |sort, look| to(&cond(&all_tags, q, sort, look, root), None));
    let more = more_link(n, all, NOTES_MAX, |n| to(&here, Some(n)));
    let qs = engram_core::py::urlencode(&here);
    // 이 목록이 곧 노트가 사는 곳이면 표시해 둔다. 좁은 화면은 목록 이름 한 줄과 사는 곳 한 줄이 같은 말일 때 하나만 보인다(page.css, 노트 1-7)
    let at_home = if home.is_some_and(|h| !searching && tags.is_empty() && narrow == [h]) { " athome" } else { "" };
    Ok(format!(
        r#"{drawn}<aside class="nlist{at_home}" aria-label="노트 목록"><div class="nlh"><a class="nall" href="/notes{}{}" title="이 목록을 노트 화면에서 열기">{}{}</a>{view}{whose}</div><ul class="log">{rows}</ul>{more}</aside>"#,
        if qs.is_empty() { "" } else { "?" },
        e(&qs),
        e(&list_name(tree, tags, q, &narrow, who)),
        if truthy(total) { format!(r#"<span class="c">{}</span>"#, str_of(total)) } else { String::new() }
    ))
}

pub fn notes_page(data: &Value, tags: &[String], q: Option<&str>, owner: &Value) -> R<String> {
    let mut counts: IndexMap<&str, &Value> = IndexMap::new();
    for t in items(at(data, "tags")?)? {
        counts.insert(s_of(at(t, "tag")?)?, at(t, "n")?);
    }
    let has = |t: &str| tags.iter().any(|x| x == t);
    let filtered = !tags.is_empty() || q.is_some_and(|q| !q.is_empty());
    let Shown { sort, year, look, who, narrow, root } = shown(data)?;
    let url = |tags: &[&str], sort: Option<&str>, look: &[(&str, &str)], n: Option<&str>| {
        let mut pairs = cond(tags, q, sort, look, root);
        pairs.extend(n.map(|n| ("n", n)));
        let qs = engram_core::py::urlencode(&pairs);
        if qs.is_empty() { "/notes".to_owned() } else { format!("/notes?{qs}") }
    };
    let href = |tags: &[&str], sort: Option<&str>| url(tags, sort, &look, None);
    let chip = |t: &str, label: &str| {
        if t.is_empty() {
            return format!(
                r#"<a class="chip{}" href="{}">{}</a>"#,
                if tags.is_empty() { " on" } else { "" },
                e(&href(&[], sort)),
                e(label)
            );
        }
        let flip: Vec<&str> = if has(t) {
            tags.iter().map(String::as_str).filter(|x| *x != t).collect()
        } else {
            tags.iter().map(String::as_str).chain([t]).collect()
        };
        format!(r#"<a class="chip{}" href="{}">{}</a>"#, if has(t) { " on" } else { "" }, e(&href(&flip, sort)), e(label))
    };
    let rest: Vec<&str> = counts.keys().copied().filter(|t| !NOTE_TYPES.contains(t)).collect();
    let mut top: Vec<&str> = rest.iter().take(NOTE_TOP_TAGS).copied().collect();
    let mut more = Vec::new();
    for t in rest.iter().skip(NOTE_TOP_TAGS) {
        if counts.get(t).map_or(Ok(0), |n| num(n))? >= NOTE_MORE_MIN && !has(t) {
            more.push(*t);
        }
    }
    let extra: Vec<&str> = tags.iter().map(String::as_str).filter(|t| !NOTE_TYPES.contains(t) && !top.contains(t)).collect();
    top.extend(extra);
    let kinds: Vec<&str> =
        NOTE_CHIPS.iter().copied().filter(|t| tags.is_empty() || counts.get(t).is_some_and(|n| truthy(n)) || has(t)).collect();
    let total = at(data, "total")?;
    let n_of = |t: &str| counts.get(t).map_or("0".to_owned(), |n| str_of(n));
    let mut chips = vec![chip("", &if filtered { "전체".to_owned() } else { format!("전체 {}", str_of(total)) })];
    // 태그 줄은 접혀 있으면 한 줄이다(옆으로 민다). 켠 태그가 줄 밖으로 밀려나지 않게 앞에 둔다
    let (on, off): (Vec<&str>, Vec<&str>) = kinds.iter().chain(&top).copied().partition(|t| has(t));
    for t in on.iter().chain(&off) {
        chips.push(chip(t, &format!("{t} {}", n_of(t))));
    }
    let fold = if more.is_empty() {
        String::new()
    } else {
        let list: String = more.iter().map(|t| chip(t, &format!("{t} {}", n_of(t)))).collect();
        format!(
            r#"<details class="tags"><summary class="chip">태그 더 보기 {}</summary><div class="chips">{list}</div></details>"#,
            more.len()
        )
    };
    let keep = |k: &str, v: &str| format!(r#"<input type="hidden" name="{k}" value="{}">"#, e(v));
    let hidden: String = tags.iter().map(|t| keep("tag", t)).chain(root.map(|r| keep("root", r))).collect();
    // 정렬 고르기와 쓴 사람 고르기. 새로 찾으면 정렬을 싣지 않아 잘 맞는 순서로 시작한다
    // 줄을 제목만으로 줄이는 「촘촘하게」 단추는 edit.js 가 정렬 칩 뒤에 붙인다(읽기만 하는 화면에는 단추를 그리지 않는다)
    let all_tags: Vec<&str> = tags.iter().map(String::as_str).collect();
    let searching = q.is_some_and(|q| !q.is_empty());
    let (view, whose) = picks(sort, searching, who, &narrow, owner, |sort, look| url(&all_tags, sort, look, None));
    // 찾기는 거르기를 들고 가고, 거르기 칸은 찾던 글자를 들고 간다. 둘 다 정렬은 싣지 않는다(기기에 남긴 정렬은 edit.js 가 다시 건다)
    let kept: String = look.iter().map(|(k, v)| keep(k, v)).collect();
    let mine: String = [("q", q.unwrap_or("")), ("who", who)].iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| keep(k, v)).collect();
    let who_only: Vec<(&str, &str)> = look.iter().copied().filter(|(k, _)| *k == "who").collect();
    let narrowing = filter_fold(data, &narrow, &format!("{hidden}{mine}"), &url(&all_tags, sort, &who_only, None))?;
    let form = format!(
        r#"<form method="get" action="/notes"><input type="search" name="q" value="{}" maxlength="200" placeholder="노트 검색" aria-label="노트 검색">{hidden}{kept}</form>"#,
        e(q.unwrap_or(""))
    );
    let rows = items(at(data, "items")?)?;
    let cap = more_link(rows.len(), num(total)?, NOTES_MAX, |n| url(&all_tags, sort, &look, Some(&n.to_string())));
    let empty = if filtered || !look.is_empty() { "일치하는 노트가 없어요" } else { "노트가 아직 없어요" };
    let here = cond(&all_tags, q, sort, &look, root);
    let from = in_of(&here);
    let li = rows.iter().map(|it| note_li(it, owner, year, &from, false, "")).collect::<R<Vec<_>>>()?;
    let body = bare("note", &log(&li, empty));
    let dangle = dangling_fold(data)?;
    let seen = note_tree::Seen { tags, searching, narrow: &narrow, sort, who, root, home: None };
    let tree = get(data, "tree")?;
    let drawn = note_tree::note_tree(tree, &seen)?;
    // 폰 세 단계(노트 1-7): 좁은 화면의 목록 위에 「< 목록 이름 수」 가 서고 누르면 나무 단계(`#ntree`)로 간다. 나무가 없으면 갈 곳이 없어 그리지 않는다.
    // 넓은 화면에서는 숨는다(page.css). 좁은 화면에서 접혀 있는 한 줄 남기기 칸을 여는 [+] 단추는 edit.js 가 단다(읽기만 하는 화면에는 단추를 그리지 않는다)
    let up = if drawn.is_empty() {
        String::new()
    } else {
        format!(
            r##"<a class="nup" href="#ntree" title="나무로">{}<span class="c">{}</span></a>"##,
            e(&list_name(tree, tags, q, &narrow, who)),
            str_of(total)
        )
    };
    Ok(page_head("노트", str_of(total))
        + &drawn
        + &up
        + &format!(
            // 머리는 두 줄: 검색, 거르는 줄(태그 한 줄 + 「태그 더 보기」 + 「정렬/거르기」). 한 줄 쓰기는 접혀 있고 [+] 단추(edit.js)가 검색 아래에 편다.
            // 「정렬/거르기」 를 펴면 정렬, 쓴 사람, 거르기, 끊긴 링크, 기억, 틀 관리가 나온다. 옆의 수는 지금 건 것(쓴 사람과 거르기)이다. 편 것은 1분 새로 고침에도 남는다(id).
            // 「틀 관리」 는 노트의 틀(칸을 정해 둔 양식)을 만들고 고치는 화면
            r#"<div class="sheet"><div class="nhead">{form}{}<div class="nbar"><div class="chips">{}</div>{fold}<details class="nopt" id="nopt"><summary class="chip">정렬/거르기{}</summary><div class="nopts">{view}{whose}{narrowing}{dangle}<a class="chip" href="/memory">기억</a><a class="chip" href="/types">틀 관리</a></div></details></div></div>{body}{cap}</div>"#,
            note_line(tag_of(tags)),
            chips.concat(),
            if look.is_empty() { String::new() } else { format!(" {}", look.len()) }
        ))
}

/// 거르기 칸(2026-12-20, 노트 0-2): 영역·프로젝트·틀·기간. 고를 것(`homes`: 사는 곳 목록, `types`: 틀 목록)은 화면이 `data` 에 실어 준다.
/// 못 읽은 목록은 그 칸만 빠진다. 주소에 실린 값이 목록에 없으면(끝난 프로젝트 등) 그 값 그대로 한 줄을 더해 골라 둔다.
/// `now` 는 지금 건 거르기, `hidden` 은 같이 들고 갈 값(태그·찾던 글자·쓴 사람), `clear` 는 거르기만 뺀 주소다.
fn filter_fold(data: &Value, now: &[(&str, &str)], hidden: &str, clear: &str) -> R<String> {
    let at_now = |k: &str| now.iter().find(|(x, _)| *x == k).map_or("", |(_, v)| *v);
    let select = |name: &str, label: &str, opts: &[(String, String)]| {
        let on = at_now(name);
        if opts.is_empty() && on.is_empty() {
            return String::new();
        }
        let mut o = r#"<option value="">전체</option>"#.to_owned();
        for (v, text) in opts {
            o += &format!(r#"<option value="{}"{}>{}</option>"#, e(v), if v == on { " selected" } else { "" }, e(text));
        }
        if !on.is_empty() && !opts.iter().any(|(v, _)| v == on) {
            o += &format!(r#"<option value="{0}" selected>{0}</option>"#, e(on));
        }
        format!(r#"<label>{label} <select name="{name}">{o}</select></label>"#)
    };
    // 프로젝트 0 은 사는 곳도 영역도 없는 노트다(나무의 「정리 안 됨」, `core.note_list`)
    let (mut areas, mut projects, mut types) = (Vec::new(), vec![("0".to_owned(), "정리 안 됨".to_owned())], Vec::new());
    if let Value::List(homes) = get(data, "homes")? {
        let name_of =
            |id: &Value| homes.iter().find(|h| get(h, "id").is_ok_and(|x| same(x, id))).and_then(|h| get(h, "name").ok()).map(str_of);
        for h in homes {
            let (id, name) = (str_of(at(h, "id")?), str_of(at(h, "name")?));
            if is(at(h, "subkind")?, "area") {
                // 작은 영역은 「큰 > 작은」(화면은 키보드 글자만, keyboard_chars.rs)
                let up = get(h, "parent_id")?;
                let big = if truthy(up) { name_of(up) } else { None };
                areas.push((id, big.map_or(name.clone(), |b| format!("{b} > {name}"))));
            } else {
                projects.push((id, name));
            }
        }
    }
    if let Value::List(rows) = get(data, "types")? {
        for t in rows {
            let name = s_of(at(t, "name")?)?;
            // 원고 글은 노트 목록에 나오지 않는다(`core.note_list`)
            if is(at(t, "kind")?, "note") && name != crate::edits::MS_TYPE {
                types.push((name.to_owned(), name.to_owned()));
            }
        }
    }
    let n = if now.is_empty() { String::new() } else { format!(" {}", now.len()) };
    let wipe = if now.is_empty() { String::new() } else { format!(r#"<a class="chip" href="{}">지우기</a>"#, e(clear)) };
    Ok(format!(
        r#"<details class="nfil" id="nfil"><summary class="chip">거르기{n}</summary><form class="nfilf fields" method="get" action="/notes">{hidden}{}{}{}<label>기간 <input type="date" name="from" value="{}" aria-label="기간 시작"></label><label>~ <input type="date" name="to" value="{}" aria-label="기간 끝"></label><button>거르기</button>{wipe}</form></details>"#,
        select("area", "영역", &areas),
        select("project", "프로젝트", &projects),
        select("type", "틀", &types),
        e(at_now("from")),
        e(at_now("to"))
    ))
}

/// 노트 본문의 `[[이름]]` 중 가리키는 곳이 없는 이름과, 노트는 있는데 절이 없는 `[[노트#절]]`.
/// 이름은 누르면 본문의 없는 링크와 같이 `/open?name=` 으로, 절은 그 노트(절 없이)로 간다.
/// `#번호` 는 글자만 낸다. `/open` 이 빈 이름의 새 노트로 보내기 때문이다. 부른 노트 링크는 그대로다.
fn dangling_fold(data: &Value) -> R<String> {
    let rows = broken_rows(data)?;
    if rows.is_empty() {
        return Ok(String::new());
    }
    let mut lines = String::new();
    for row in &rows {
        let name = s_of(at(row, "name")?)?;
        let hash_id = name.strip_prefix('#').is_some_and(|rest| (1..=18).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_digit()));
        let target = get(row, "target")?;
        let label = if truthy(target) {
            format!(r#"<a href="/item/{}">{}</a>"#, e(&str_of(target)), e(name))
        } else if hash_id {
            e(name)
        } else {
            let href = format!("/open?{}", engram_core::py::urlencode(&[("name", name)]));
            format!(r#"<a href="{}">{}</a>"#, e(&href), e(name))
        };
        let n = num(at(row, "n")?)?;
        let callers = items(at(row, "items")?)?;
        let mut links = String::new();
        for it in callers {
            links.push(' ');
            links.push_str(&item_a(it)?);
        }
        let rest = n - callers.len() as i128;
        let more = if rest > 0 { format!(r#" <span class="m">외 {rest}</span>"#) } else { String::new() };
        lines.push_str(&format!(r#"<li>{label} <span class="m">{n}</span>{links}{more}</li>"#));
    }
    Ok(format!(r#"<details class="dangle"><summary class="chip">끊긴 링크 {}</summary><ul>{lines}</ul></details>"#, rows.len()))
}

/// 끊긴 링크 칩의 줄들: 없는 이름과 없는 절.
fn broken_rows(data: &Value) -> R<Vec<Value>> {
    let mut rows = match get(data, "dangling")? {
        Value::List(rows) => rows.clone(),
        _ => Vec::new(),
    };
    rows.extend(missing_sections(get(data, "sections")?)?);
    Ok(rows)
}

/// 화면 칩 「끊긴 링크 N」의 N(`draw_days` 가 하루 한 줄로 남긴다).
pub fn broken_count(data: &Value) -> R<usize> {
    Ok(broken_rows(data)?.len())
}

/// `core.section_refs` 가 준 `[[노트#절]]` 가운데 대상 노트에 그 절 제목이 없는 것. 끊긴 링크 줄 꼴(`name`, `n`, `items`, `target`).
/// 절은 대상의 어느 쪽에든 있으면 끊긴 것이 아니다. 누르면 노트 화면이 그 쪽으로 간다(`/heads`, edit.js).
/// 제목 id 는 API 가 나눈 쪽들(`body_pages`)을 화면 쪽(`mdhtml::seam_pages`)으로 다시 나눠 노트 화면과 같이 그린 `mdhtml::page_heads` 다.
/// 이어 붙여 한 화면에 보이는 노트(`JOIN_PARTS` 쪽까지)는 이은 본문 하나로 매긴다.
/// 같은 노트 안 `[[#절]]` 은 부른 노트가 대상이라, 묶음 열쇠는 대상과 원문이다. 부른 수가 많은 순, 같으면 원문 순.
fn missing_sections(got: &Value) -> R<Vec<Value>> {
    if !matches!(got, Value::Dict(_)) {
        return Ok(Vec::new());
    }
    let (Value::List(refs), Value::List(targets)) = (get(got, "refs")?, get(got, "targets")?) else { return Ok(Vec::new()) };
    let mut ids: IndexMap<String, IndexMap<String, usize>> = IndexMap::new();
    for t in targets {
        let Value::List(pages) = get(t, "body_pages")? else { continue };
        let mut pages: Vec<String> = pages.iter().map(str_or).collect();
        let note = is(get(t, "kind")?, "note");
        // 화면과 같은 쪽: 이어 붙이거나, 화면 쪽 경계(`seam_pages`)로
        pages = if note && pages.len() <= crate::screen::JOIN_PARTS { vec![pages.concat()] } else { mdhtml::seam_pages(&pages) };
        let title = str_or(get(t, "title")?);
        ids.insert(str_of(at(t, "id")?), mdhtml::page_heads(&pages, note.then_some(title.as_str())));
    }
    let mut groups: IndexMap<(String, String), Vec<Value>> = IndexMap::new();
    for r in refs {
        let aim = s_of(at(r, "ref")?)?;
        let target = at(r, "target")?;
        let Some(frag) = mdhtml::heading_frag(aim) else { continue };
        if ids.get(&str_of(target)).is_none_or(|have| have.contains_key(&frag)) {
            continue;
        }
        let caller = Value::dict([("id", at(r, "id")?.clone()), ("title", at(r, "title")?.clone())]);
        groups.entry((str_of(target), aim.to_owned())).or_default().push(caller);
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by(|((_, a), x), ((_, b), y)| y.len().cmp(&x.len()).then_with(|| a.cmp(b)));
    Ok(groups
        .into_iter()
        .take(100)
        .map(|((target, name), mut callers)| {
            let n = Value::int(callers.len() as i128);
            callers.truncate(20);
            Value::dict([("name", Value::str(name)), ("n", n), ("items", Value::List(callers)), ("target", Value::Int(target))])
        })
        .collect())
}

/// 목록 끝의 「더 보기」. 보인 수가 전체보다 적을 때만 나온다. `cap` 에 이른 뒤에는 링크 대신 좁혀 보라는 말을 낸다.
/// 노트 목록에서는 누르면 쪽을 옮기지 않고 다음 줄만 덧붙인다(edit.js). 스크립트가 없으면 이 링크로 간다.
fn more_link(shown: usize, total: i128, cap: usize, href: impl Fn(usize) -> String) -> String {
    if total <= shown as i128 {
        return String::new();
    }
    let note = format!("{shown}/{total}개 표시");
    if shown >= cap {
        return format!(r#"<p class="m">{note} | 더 줄이려면 검색이나 태그로 좁혀 보세요</p>"#);
    }
    let next = (shown + PAGE_ROWS).min(cap);
    format!(r#"<p class="more"><a class="chip" href="{}">{PAGE_ROWS}개 더 보기</a> <span class="m">{note}</span></p>"#, e(&href(next)))
}

/// 비교용 이름: 소문자로 바꾸고 띄어쓰기와 `-_.`를 뺀 것. 이것이 같으면 표기만 다른 태그다.
fn tag_key(tag: &str) -> String {
    tag.chars().flat_map(char::to_lowercase).filter(|c| !c.is_whitespace() && !matches!(c, '-' | '_' | '.')).collect()
}

/// `long`이 `short`를 앞이나 뒤에 품는가(「AI노래」는 「노래」를 품는다). 한 글자 이름은 보지 않는다.
/// 영문·숫자는 낱말이 끊기는 자리에서만 본다(「cat」과 「cats」, 「2026」과 「12026」은 다른 태그다).
fn holds(long: &[char], short: &[char]) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric();
    let n = short.len();
    n >= 2
        && long.len() > n
        && ((long.starts_with(short) && !(word(short[n - 1]) && word(long[n])))
            || (long.ends_with(short) && !(word(short[0]) && word(long[long.len() - n - 1]))))
}

/// 묶음 하나: 왜 묶였는지, 처음부터 모두 골라 둘지, 태그들(맨 앞이 합칠 이름).
type TagGroup<'a> = (&'static str, bool, Vec<&'a Value>);

/// 합칠 만한 태그 묶음 세 가지. 글자 한두 개 차이로는 묶지 않는다(「감자」와 「감지」는 다른 낱말이다).
/// 1. 표기만 다름: 대소문자·띄어쓰기·`-_.`만 다르다. 모두 골라 둔다.
/// 2. 품는 이름: 드물게 쓴 태그(`RARE`번 이하)가 다른 태그 이름을 앞이나 뒤에 품는다. 품긴 이름이 맨 앞이다.
/// 3. 자주 같이 붙음: API가 준 쌍(`pairs`).
///
/// 2와 3은 뜻이 다를 수 있어 맨 앞만 골라 둔다. 묶음 안은 보호 태그, 그다음 많이 쓴 순서(받은 순서)다.
/// ponytail: 모든 쌍을 본다(O(n²)). 태그 수백 개까지는 화면 한 번에 몇 ms다. 수천 개가 되면 길이별로 나눠 본다.
fn similar_tags<'a>(all: &'a [Value], pairs: &[Value]) -> R<Vec<TagGroup<'a>>> {
    const RARE: i128 = 3;
    let names = all.iter().map(|t| s_of(at(t, "tag")?)).collect::<R<Vec<_>>>()?;
    let keys: Vec<String> = names.iter().map(|n| tag_key(n)).collect();
    let low: Vec<Vec<char>> = names.iter().map(|n| n.chars().flat_map(char::to_lowercase).collect()).collect();
    let guarded = all.iter().map(|t| Ok(truthy(at(t, "protected")?))).collect::<R<Vec<_>>>()?;
    let mut out: Vec<TagGroup<'a>> = Vec::new();
    let mut push = |why, all_on, mut g: Vec<usize>| {
        g.sort_by_key(|&i| !guarded[i]);
        out.push((why, all_on, g.into_iter().map(|i| &all[i]).collect()));
    };
    for i in 0..all.len() {
        if !keys[..i].contains(&keys[i]) {
            let g: Vec<usize> = (i..all.len()).filter(|&j| keys[j] == keys[i]).collect();
            if g.len() > 1 {
                push("표기만 다름", true, g);
            }
        }
    }
    for i in 0..all.len() {
        let mut g = vec![i];
        for j in 0..all.len() {
            if !guarded[j] && keys[j] != keys[i] && holds(&low[j], &low[i]) && int_get(&all[j], "n", 0)? <= RARE {
                g.push(j);
            }
        }
        if g.len() > 1 {
            push("품는 이름", false, g);
        }
    }
    for p in pairs {
        let spot = |k| Ok(names.iter().position(|n| at(p, k).and_then(s_of).is_ok_and(|x| x == *n)));
        if let (Some(a), Some(b)) = (spot("a")?, spot("b")?)
            && keys[a] != keys[b]
        {
            push("자주 같이 붙음", false, vec![a.min(b), a.max(b)]);
        }
    }
    Ok(out)
}

/// 「비슷한 이름」 카드. 묶음마다 작은 태그 양식 하나라 미리 보기와 실행은 위 양식과 같은 길(`tagGo`)을 탄다. 저절로 합치지 않는다.
fn similar_card(all: &[Value], pairs: &[Value]) -> R<String> {
    let groups = similar_tags(all, pairs)?;
    let mut lines = String::new();
    for (why, all_on, g) in &groups {
        let mut picks = String::new();
        for (i, t) in g.iter().enumerate() {
            let tag = es(t, "tag")?;
            picks += &format!(
                r#"<label><input type="checkbox" name="t" value="{tag}"{}> {tag}</label><span class="m">{}</span>"#,
                if *all_on || i == 0 { " checked" } else { "" },
                str_of(at(t, "n")?)
            );
        }
        lines += &format!(
            r#"<li><form class="tagform"><select name="tag_op" hidden><option value="merge">합치기</option></select><input type="hidden" name="target"><span class="m">{why}</span>{picks}<button type="button" data-tag-go="look">합치기</button><span class="ask" hidden></span><p class="picked m" hidden></p>{SAID}</form></li>"#
        );
    }
    let body = if groups.is_empty() {
        r#"<p class="m">합칠 만한 태그가 없어요</p>"#.to_owned()
    } else {
        format!(
            r#"<p class="m">선택한 태그를 그중 맨 앞 이름으로 합쳐요. 표기만 다른 묶음은 모두 선택해 두었어요. 나머지 묶음은 합칠 태그를 선택해 주세요. '합치기'를 누르면 바뀔 항목을 먼저 보여 줘요.</p><ul class="simlist">{lines}</ul>"#
        )
    };
    Ok(card_opt("note", "비슷한 이름", groups.len(), &body, Opt { anchor: "similar", ..Opt::default() }))
}

/// 태그 정리. 고른 태그로 미리 보기를 먼저 보고 실행한다. 작업은 아래에서 되돌린다.
pub fn tags_page(data: &Value, top: &Value, shown: usize) -> R<String> {
    let (all, aliases, ops) = (items(at(data, "tags")?)?, items(at(data, "aliases")?)?, items(at(data, "ops")?)?);
    let rows = &all[..all.len().min(shown)];
    let mut limits = String::new();
    for (n, label) in [(Value::Null, "전체"), (Value::int(1), "한 번만 쓴 태그"), (Value::int(4), "4번 이하")] {
        let href = if matches!(n, Value::Null) { "/tags".to_owned() } else { format!("/tags?max={}", str_of(&n)) };
        limits += &format!(r#"<a class="chip{}" href="{href}">{label}</a>"#, if same(&n, top) { " on" } else { "" });
    }
    limits += r##"<a class="chip" href="/tags#similar">비슷한 이름</a>"##;
    let each = |t: &Value| -> R<String> {
        let mut bits = vec![format!(r#"<span class="m">{}</span>"#, str_of(at(t, "n")?))];
        for (k, name) in [("notes", "노트"), ("tasks", "할 일"), ("events", "일정")] {
            let n = at(t, k)?;
            if truthy(n) {
                bits.push(format!(r#"<span class="m">{name} {}</span>"#, str_of(n)));
            }
        }
        Ok(bits.concat())
    };
    let mut lines = String::new();
    let most = rows.iter().map(|t| int_get(t, "n", 0)).collect::<R<Vec<_>>>()?.into_iter().max().unwrap_or(0);
    for t in rows {
        let tag = es(t, "tag")?;
        lines += &format!(
            r#"<li><label><input type="checkbox" name="t" value="{tag}"> {tag}</label>{}{}{}</li>"#,
            if truthy(at(t, "protected")?) { state_chip("보호") } else { String::new() },
            each(t)?,
            bar(int_get(t, "n", 0)?, most)
        );
    }
    let choices: String = TAG_WORK.iter().map(|(k, v)| format!(r#"<option value="{k}">{v}</option>"#)).collect();
    let bar = format!(
        r#"<div class="tagbar fields"><select name="tag_op" aria-label="태그 작업">{choices}</select><input name="target" maxlength="60" placeholder="합칠 이름" aria-label="합칠 이름"><button type="button" data-tag-go="look">미리 보기</button><span class="ask" hidden></span><p class="picked m" role="status">선택한 태그 없음</p>{SAID}</div>"#
    );
    let work = format!(r#"<form class="tagform">{bar}<ul class="taglist">{lines}</ul></form>"#);
    let mut done = String::new();
    for o in ops {
        let undone = truthy(at(o, "undone_at")?);
        let op = at(o, "op")?;
        let word = TAG_WORK.iter().find(|x| is(op, x.0)).ok_or_else(|| crash("KeyError: op"))?.1;
        let target = at(o, "target")?;
        done += &format!(
            r#"<li>{word} {}{} <span class="m">{}개</span>{}{}</li>"#,
            e(&joined(at(o, "tags")?, ", ")?),
            if truthy(target) { format!(" -> {}", e(s_of(target)?)) } else { String::new() },
            str_of(at(o, "n")?),
            if undone { format!(" {}", state_chip("되돌림")) } else { String::new() },
            if undone {
                String::new()
            } else {
                format!(r#" <button type="button" data-tag-undo="{}">되돌리기</button>"#, str_of(at(o, "id")?))
            }
        );
    }
    let mut named = String::new();
    for a in aliases {
        named += &format!("<li>{} -> {}</li>", es(a, "alias")?, es(a, "tag")?);
    }
    let base = if truthy(top) { format!("/tags?max={}&", str_of(top)) } else { "/tags?".to_owned() };
    let more = more_link(rows.len(), all.len() as i128, usize::MAX, |n| format!("{base}n={n}"));
    let mut out = page_head("태그", all.len())
        + &format!(r#"<div class="sheet"><div class="chips">{limits}</div>{}{more}"#, card("note", "태그", all.len(), &work));
    // 거른 목록(`?max=`)에는 견줄 상대가 빠져 있으니 전체 보기에서만 묶는다
    if !truthy(top) {
        // `pairs`는 함수 파일이 아직 안 올라간 DB에는 없다
        let pairs = match cli::get_key(data, "pairs")? {
            Some(p) => items(p)?,
            None => &[],
        };
        out += &similar_card(all, pairs)?;
    }
    if !ops.is_empty() {
        out += &card("note", "최근 작업", ops.len(), &format!("<ul>{done}</ul>"));
    }
    if !aliases.is_empty() {
        out += &card("note", "합친 이름", aliases.len(), &format!("<ul>{named}</ul>"));
    }
    Ok(out + "</div>")
}

pub fn retro_page(data: &Value, owner: &Value) -> R<String> {
    let (rows, total) = (items(at(data, "items")?)?, at(data, "total")?);
    let cap = if num(total)? > rows.len() as i128 { format!(r#"<p class="m">앞 {}개</p>"#, rows.len()) } else { String::new() };
    let li = rows.iter().map(|it| found_li(it, owner)).collect::<R<Vec<_>>>()?;
    let body = bare("note", &log(&li, "회고가 아직 없어요"));
    Ok(page_head(RETRO, str_of(total)) + &format!(r#"<div class="sheet cols">{}{body}{cap}</div>"#, note_form(Some(RETRO))))
}

/// 새 노트 태그 칩. `on` 에 든 것이 미리 골라진다.
fn tag_chips(types: &[&str], on: &[&str]) -> String {
    types
        .iter()
        .map(|t| format!(r##"<button type="button" class="nt" data-tag="{}" aria-pressed="{}">#{}</button>"##, e(t), on.contains(t), e(t)))
        .collect()
}

/// 「파일 가져오기」: .md·.txt 여러 개를 한 번에 노트로 만든다(고른 태그가 붙는다).
const IMPORT: &str = r#"<button type="button" class="nimp">파일 가져오기</button><input type="file" class="nimp" multiple accept=".md,.markdown,.txt,text/markdown,text/plain" hidden>"#;

/// 「웹에서 담기」: 북마크 막대로 끌어다 놓는 링크. 다른 사이트에서 누르면 그 페이지의 제목·주소·고른 문장을 들고 편집기가 열린다.
/// 북마클릿 글은 화면이 뜬 뒤 edit.js 가 이 화면의 주소로 만들어 넣는다(HTML 에는 스크립트 주소가 없다). 폰에서는 숨는다.
const CLIP: &str = r#"<a class="nclip" href="/notes/new" title="북마크 막대로 끌어다 놓고, 담을 웹 페이지에서 누르세요">웹에서 담기</a>"#;

/// 회고 페이지의 남기기 칸. 첫 줄이 제목, 태그는 칩으로 고르고(보던 태그가 미리 골라짐) ⌘Enter 로 남긴다.
pub fn note_form(tag: Option<&str>) -> String {
    let retro = tag == Some(RETRO);
    let types: &[&str] = if retro { &[RETRO] } else { &NOTE_CHIPS };
    let pick = tag.filter(|t| types.contains(t)).unwrap_or(types[0]);
    let chips = tag_chips(types, &[pick]);
    // 회고는 손으로 쓴다
    let import = if retro { "" } else { IMPORT };
    format!(
        r#"<form class="note fields"><textarea name="log" rows="3" maxlength="10000" placeholder="{} 남기기 | 첫 줄이 제목 | Cmd+Enter" aria-label="노트"></textarea><button class="pri">남기기</button><span class="nts"><span class="m">새 노트 태그</span>{chips}{import}</span>{SAID}</form>"#,
        if retro { "회고" } else { "노트" }
    )
}

/// 노트 목록 위의 한 줄 입력(2026-12-15). Enter 로 바로 남기고, 「편집기」 는 쓰던 글을 들고 편집기(/notes/new)로 간다(edit.js).
fn note_line(tag: Option<&str>) -> String {
    let pick = tag.filter(|t| NOTE_CHIPS.contains(t)).unwrap_or(NOTE_CHIPS[0]);
    let chips = tag_chips(&NOTE_CHIPS, &[pick]);
    let href = format!("/notes/new?{}", engram_core::py::urlencode(&[("tag", pick)]));
    format!(
        r#"<form class="note fields" data-line><textarea name="log" rows="1" maxlength="10000" placeholder="노트 추가 | 오늘 배운 것" aria-label="노트"></textarea><a class="nfull" href="{}" title="쓰던 글을 들고 편집기로 열기">편집기</a><button class="pri">남기기</button><span class="nts"><span class="m">새 노트 태그</span>{chips}{IMPORT}{CLIP}</span>{SAID}</form>"#,
        e(&href)
    )
}

/// 편집기 옆 칸에 미리 넣어 두는 태그 이름 수(자동 완성).
const SIDE_TAGS: usize = 300;

/// 편집기 옆 칸의 태그 자동 완성 목록. `known` 은 `/tags` 가 준 태그 목록(읽지 못했으면 Null).
fn tag_names(known: &Value) -> R<String> {
    let mut names = String::new();
    if let Value::Dict(_) = known {
        for t in items(at(known, "tags")?)?.iter().take(SIDE_TAGS) {
            names += &format!(r#"<option value="{}">"#, es(t, "tag")?);
        }
    }
    Ok(names)
}

/// 편집기 한 벌에 채울 것. `open` 은 `<form …>` 여는 글, `area` 는 글 칸, `rows` 는 옆 칸 맨 위(제목 칸)와 맨 아래(연결)에 더할 줄.
struct Ned<'a> {
    open: String,
    area: String,
    back: String,
    title: String,
    pick: String,
    said: String,
    send: &'a str,
    top: String,
    chips: String,
    names: String,
    day: String,
    options: String,
    bottom: String,
}

/// 편집기(form.ned, 2026-12-15). 위 막대(뒤로, 제목, 저장 상태, 미리보기·그림·파일, 정보, 저장 단추), 화면 높이를 다 쓰는 글 칸,
/// 옆 칸(태그·날짜·프로젝트·목차)이다. 글 칸 도우미와 옆 칸 움직임은 compose.js 가 붙이고, 저장은 edit.js 가 한다.
fn ned_form(n: Ned<'_>) -> String {
    let Ned { open, area, back, title, pick, said, send, top, chips, names, day, options, bottom } = n;
    format!(
        r##"{open}{area}<div class="nbar"><a class="nback" href="{back}"><svg class="i" aria-hidden="true"><use href="#i-chevron-left"/></svg>노트</a><h1 class="nttl">{title}</h1>{pick}<span class="nstate m" role="status"></span><span class="ntools"></span><button type="button" class="ninfo" aria-controls="nside" aria-expanded="true">정보</button><button class="pri">{send}</button></div>{said}<aside class="nside" id="nside" aria-label="노트 정보">{top}<div class="nsec"><span class="m">태그</span><span class="nts">{chips}</span><input type="text" class="ntag" maxlength="60" list="ntags" autocomplete="off" placeholder="태그 더하기 | Enter" aria-label="태그 더하기"><datalist id="ntags">{names}</datalist></div><label class="nsec"><span class="m">날짜</span><input type="date" name="day" value="{day}"></label><label class="nsec"><span class="m">프로젝트</span><select name="project_id">{options}</select></label><div class="nsec"><span class="m">목차</span><ol class="ntoc"></ol></div>{bottom}<button type="button" class="nshut">닫기</button></aside></form>"##
    )
}

/// 새 노트의 틀 고르기 칸(2026-12-21, 노트 0-6). 위 막대의 제목 옆에 온다. 고른 틀이 새 노트의 틀이 되고(만든 뒤에는 못 바꾼다),
/// 그 틀에 본문 틀이 있으면 글 칸의 제목 줄 아래가 비어 있을 때 채워진다(`data-body`, 자리 표시는 compose.js 의 ntype 이 `core.type_body` 처럼 바꾼다).
/// 틀 표의 「+ 새 항목」 처럼 고칠 수 있는 노트 틀만 낸다(`type_editable`). 꼭 채울 칸이 있는 틀은 이 화면에 칸이 없어 만들지 못하니 뺀다.
/// 가져오기용 틀도 뺀다: 가져올 때 옛 값을 적어 둔 칸(`cli::SNAPSHOT_PROPS`, 「가져온 날짜」 들)이 있는 틀이고, 새 노트에 고를 일이 없다.
/// 고를 틀이 없거나 틀 목록을 못 읽었으면(`Null`) 칸을 내지 않는다.
fn type_pick(types: &Value) -> R<String> {
    let Value::List(list) = types else { return Ok(String::new()) };
    let brought = |p: &Value| get(p, "name").is_ok_and(|n| cli::SNAPSHOT_PROPS.iter().any(|s| is(n, s)));
    let skip = |t: &Value| {
        get(t, "props").is_ok_and(|ps| items(ps).is_ok_and(|ps| ps.iter().any(|p| get(p, "required").is_ok_and(truthy) || brought(p))))
    };
    let mut opts = String::new();
    for t in list.iter().filter(|t| crate::edits::type_editable(t) && !skip(t)) {
        // 옛 API 는 body 를 주지 않는다. 줄 바꿈은 속성값에서 글자 참조로 적는다
        let body = get(t, "body").map(str_or).unwrap_or_default();
        opts += &format!(r#"<option value="{0}" data-body="{1}">{0}</option>"#, es(t, "name")?, e(&body).replace('\n', "&#10;"));
    }
    if opts.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        r#"<select class="ntype" name="type" aria-label="틀" title="새 노트의 틀. 본문 틀이 있으면 빈 글 칸에 채워져요"><option value="">틀 없음</option>{opts}</select>"#
    ))
}

/// 새 노트 편집기(/notes/new). 첫 줄이 제목이고, 저장은 목록의 남기기와 같은 길(edit.js 의 note)이다.
/// `tags` 는 주소의 `?tag=` 들(없으면 메모), `known` 은 `/tags` 가 준 태그 목록, `choices` 는 프로젝트 목록, `types` 는 `/types` 가 준 틀 목록이다.
pub fn note_new(tags: &[String], known: &Value, choices: &Value, types: &Value, today: Date) -> R<String> {
    let pick = type_pick(types)?;
    let mut types: Vec<&str> = NOTE_CHIPS.to_vec();
    types.extend(tags.iter().map(String::as_str).filter(|t| !NOTE_CHIPS.contains(t)));
    let on: Vec<&str> = if tags.is_empty() { vec![NOTE_CHIPS[0]] } else { tags.iter().map(String::as_str).collect() };
    let home = Value::dict([("project_id", Value::Null)]);
    Ok(ned_form(Ned {
        open: r#"<form class="note ned fields" aria-label="새 노트">"#.to_owned(),
        area: format!(
            r#"<textarea name="log" rows="12" maxlength="{}" placeholder="첫 줄이 제목 | [[ 로 연결 | / 로 명령 | Cmd+Enter 남기기" aria-label="노트"></textarea>"#,
            crate::edits::NOTE_MAX
        ),
        back: "/notes".to_owned(),
        title: "새 노트".to_owned(),
        pick,
        said: SAID.to_owned(),
        send: "남기기",
        top: String::new(),
        chips: tag_chips(&types, &on),
        names: tag_names(known)?,
        day: today.iso(),
        options: project_options(&home, choices)?,
        bottom: String::new(),
    }))
}

/// 편집기가 서버로 저절로 저장하기까지 쉬는 시간(초, 노트 4-2). 마지막으로 손댄 뒤 이만큼 지나면 보낸다. 시작 값이고 써 보고 바꾼다.
const NOTE_IDLE_SECS: u32 = 30;

/// 있는 노트를 같은 편집기로 고친다(/item/<id>/edit, 2026-12-15). 글 칸은 본문이고 제목은 옆 칸 맨 위에 있다.
/// 바뀐 칸만 본문 고치기(iset)로 보낸다(edit.js 의 nsave). 그사이 다른 곳에서 바뀌었으면 저장하지 않고 알린다.
/// 저장해도 편집기에 머물고, 손댄 뒤 `data-idle` 초를 쉬거나 화면을 떠날 때 저절로 저장한다(노트 4-2).
/// `shares` 는 이 노트의 공유 목록(`/shares?item=`)이다. 「자동 반영」 을 켠 살아 있는 링크가 있으면 저장할 때마다 바깥 사본이 바뀌므로
/// 저절로 저장하지 않고 「저장」 을 누를 때만 보낸다(`data-hold`, 결정 11). 목록을 못 읽었으면(목록이 아니면) 켰는지 알 수 없어 같은 쪽으로 둔다.
/// 옆 칸 끝에는 이 노트의 연결(`/links`, 날짜 포함)이 온다. `it` 은 본문이 통째로 든 노트여야 한다(`whole_body`).
/// `back` 은 저장하거나 뒤로 갈 때 돌아갈 노트 화면 주소다(이 편집기를 연 목록의 조건 `in=` 을 싣는다).
pub fn note_edit(it: &Value, links: &Value, known: &Value, choices: &Value, back: &str, shares: &Value) -> R<String> {
    let id = id_of(it, "id")?;
    let live = |l: &Value| get(l, "auto").is_ok_and(truthy) && !get(l, "expired").is_ok_and(truthy);
    let (hold, held) = match shares {
        Value::List(rows) if !rows.iter().any(live) => ("", ""),
        Value::List(_) => (r#" data-hold="share""#, "자동 반영 켜짐: 저장을 눌러야 나갑니다"),
        _ => (r#" data-hold="unknown""#, "공유 상태를 읽지 못해 자동 저장을 껐어요. 저장을 눌러야 저장돼요"),
    };
    let have: Vec<&str> = items(at(it, "tags")?)?.iter().map(s_of).collect::<R<_>>()?;
    let mut types: Vec<&str> = NOTE_CHIPS.to_vec();
    types.extend(have.iter().copied().filter(|t| !NOTE_CHIPS.contains(t)));
    let linked = shown_links(links, &[])?;
    Ok(ned_form(Ned {
        open: format!(
            r#"<form class="note ned fields" data-id="{id}" data-version="{}" data-idle="{NOTE_IDLE_SECS}"{hold} aria-label="노트 고치기">"#,
            id_of(it, "version")?
        ),
        area: format!(
            r#"<textarea name="body" rows="12" maxlength="{}" placeholder="여기에 쓰기 시작 | [[ 로 연결 | / 로 명령 | Cmd+Enter 저장" aria-label="본문">{}</textarea>"#,
            crate::edits::NOTE_MAX,
            // 글 칸의 첫 줄바꿈은 브라우저가 버린다. 하나 더 넣어 본문 맨 앞 빈 줄을 지킨다
            format_args!("\n{}", es_or(at(it, "body")?)?)
        ),
        back: e(back),
        title: es(it, "title")?,
        pick: String::new(),
        said: format!(r#"<p class="said note" role="status">{held}</p>"#),
        send: "저장",
        top: format!(
            r#"<label class="nsec"><span class="m">제목</span><input type="text" name="title" maxlength="200" required value="{}"></label>"#,
            es(it, "title")?
        ),
        chips: tag_chips(&types, &have),
        names: tag_names(known)?,
        day: es_or(at(it, "day")?)?,
        options: project_options(it, choices)?,
        bottom: format!(r#"<div class="nsec nlinks"><span class="m">연결 {}</span>{}</div>"#, linked.len(), link_rows(&linked)?),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 새 노트의 틀 고르기 칸: 고칠 수 있는 노트 틀만, 꼭 채울 칸이 있는 틀과 가져오기용 틀은 빼고 낸다. 본문 틀은 글자로만 들어간다.
    #[test]
    fn type_pick_lists_note_types_the_editor_can_make() {
        let types = json::loads(
            r###"[{"name": "장<소>", "kind": "note", "props": [], "body": "## 한줄평\n\n- \"좋음\" <b> {{date}}"},
                {"name": "독서", "kind": "note", "props": [{"name": "저자", "format": "text"}]},
                {"name": "기억", "kind": "note", "props": [{"name": "종류", "format": "select", "options": ["선호"], "required": true}], "body": "x"},
                {"name": "루틴", "kind": "note", "props": []}, {"name": "원고 글", "kind": "note", "props": []},
                {"name": "옛 노트", "kind": "note", "props": [{"name": "가져온 칸", "format": "text"}, {"name": "가져온 날짜", "format": "date"}]},
                {"name": "project", "kind": "project", "props": []}]"###,
        )
        .unwrap();
        assert_eq!(
            type_pick(&types).unwrap(),
            concat!(
                r#"<select class="ntype" name="type" aria-label="틀" title="새 노트의 틀. 본문 틀이 있으면 빈 글 칸에 채워져요"><option value="">틀 없음</option>"#,
                r###"<option value="장&lt;소&gt;" data-body="## 한줄평&#10;&#10;- &quot;좋음&quot; &lt;b&gt; {{date}}">장&lt;소&gt;</option>"###,
                r#"<option value="독서" data-body="">독서</option></select>"#
            )
        );
        // 고를 틀이 없거나 틀 목록을 못 읽었으면 칸이 없다
        assert_eq!(type_pick(&json::loads(r#"[{"name": "루틴", "kind": "note", "props": []}]"#).unwrap()).unwrap(), "");
        assert_eq!(type_pick(&Value::Null).unwrap(), "");
    }

    #[test]
    fn tag_rows_show_use_as_bars_against_the_most_used_tag() {
        let data = json::loads(
            r#"{"aliases": [], "ops": [], "tags": [
                {"tag": "메모", "n": 8, "notes": 8, "tasks": 0, "events": 0, "protected": true},
                {"tag": "카페", "n": 2, "notes": 1, "tasks": 1, "events": 0, "protected": false}]}"#,
        )
        .unwrap();
        let html = tags_page(&data, &Value::Null, PAGE_ROWS).unwrap();
        assert!(
            html.contains(&format!(
                r#"<span class="state">보호</span><span class="m">8</span><span class="m">노트 8</span>{}</li>"#,
                bar(8, 8)
            )),
            "{html}"
        );
        assert!(
            html.contains(&format!(
                r#"</label><span class="m">2</span><span class="m">노트 1</span><span class="m">할 일 1</span>{}</li>"#,
                bar(2, 8)
            )),
            "{html}"
        );
    }

    /// 노트 한 장 화면의 왼쪽 틀: 나무 뒤에 목록 칸이 온다. 줄의 링크와 머리는 그 목록의 조건을 들고, 지금 노트의 줄이 표시된다.
    #[test]
    fn note_side_draws_the_tree_and_the_list_the_note_was_opened_from() {
        let row = |id: i64, title: &str| {
            format!(
                r#"{{"id": {id}, "title": "{title}", "excerpt": "", "tags": ["메모"], "day": "2026-10-27", "created_by": "mybot", "said_by": "bot"}}"#
            )
        };
        let tree = r#"{"total": 9, "bot": 4, "pinned": 1, "loose": 3, "areas": [{"id": 20, "name": "집", "parent_id": null, "n": 5}],
                       "projects": [{"id": 7, "name": "가게 <b>", "subkind": "project", "n": 2, "areas": [20]}], "types": [], "today": [],
                       "tags": [{"tag": "메모", "n": 2}]}"#;
        let data = |tree: &str, rows: &str| {
            json::loads(&format!(r#"{{"today": "2026-12-20", "look": {{"who": "bot"}}, "tree": {tree}{rows}}}"#)).unwrap()
        };
        let (tags, owner) = (["메모".to_owned()], Value::str("user"));
        let rows = format!(r#", "total": 2, "items": [{}, {}]"#, row(7, "첫 <b>"), row(8, "둘째"));
        let html = note_side(&data(tree, &rows), &tags, None, &owner, "8", None, "/item/8").unwrap();
        assert!(html.starts_with(r#"<details class="ntree" id="ntree">"#), "{html}");
        // 나무는 그 목록의 가지를 표시한다
        assert!(
            html.contains(r#"href="/notes?tag=%EB%A9%94%EB%AA%A8&amp;who=bot" aria-current="page"><span class="tn">메모</span>"#),
            "{html}"
        );
        // 머리: 목록 이름과 수(그 목록의 /notes 로), 정렬과 쓴 사람은 이 노트 화면에 머문 채 in= 만 바꾼다
        assert!(
            html.contains(
                r#"</details><aside class="nlist" aria-label="노트 목록"><div class="nlh"><a class="nall" href="/notes?tag=%EB%A9%94%EB%AA%A8&amp;who=bot" title="이 목록을 노트 화면에서 열기">메모<span class="c">2</span></a><details class="nsort"><summary class="chip">정렬: 만든 순</summary>"#
            ),
            "{html}"
        );
        assert!(
            html.contains(r#"<a class="chip" data-sort="title" href="/item/8?in=tag%3A%EB%A9%94%EB%AA%A8&amp;in=sort%3Atitle&amp;in=who%3Abot">제목순</a>"#),
            "{html}"
        );
        assert!(
            html.contains(concat!(
                r#"<summary class="chip">쓴 사람: 봇 글</summary><div class="nsorts"><a class="chip" href="/item/8?in=tag%3A%EB%A9%94%EB%AA%A8">내 글</a>"#,
                r#"<a class="chip on" href="/item/8?in=tag%3A%EB%A9%94%EB%AA%A8&amp;in=who%3Abot">봇 글</a>"#
            )),
            "{html}"
        );
        assert!(html.contains(r#"<a href="/item/7?in=tag%3A%EB%A9%94%EB%AA%A8&amp;in=who%3Abot">첫 &lt;b&gt;</a>"#), "{html}");
        assert!(html.contains(r#"<a href="/item/8?in=tag%3A%EB%A9%94%EB%AA%A8&amp;in=who%3Abot" aria-current="true">둘째</a>"#), "{html}");
        assert_eq!(html.matches(r#"aria-current="true""#).count(), 1, "{html}");
        assert!(html.ends_with("</ul></aside>") && !html.contains("더 보기"), "{html}");
        // 목록을 못 읽었으면 칸에 머리만 서고, 조건이 없으면 주소도 맨 모양이다(이름은 「전체」, 줄의 링크는 in=all)
        let bare = json::loads(&format!(r#"{{"tree": {tree}}}"#)).unwrap();
        let html = note_side(&bare, &[], None, &owner, "8", None, "/item/8").unwrap();
        assert!(
            html.contains(r#"<a class="nall" href="/notes" title="이 목록을 노트 화면에서 열기">전체</a>"#)
                && html.ends_with(r#"<ul class="log"></ul></aside>"#),
            "{html}"
        );
        assert!(html.contains(r#"href="/item/8?in=sort%3Atitle">제목순</a>"#), "{html}");
        // 나무를 못 읽었으면(옛 API) 틀이 없다
        assert_eq!(note_side(&data("null", &rows), &tags, None, &owner, "8", None, "/item/8").unwrap(), "");
    }

    /// 목록 칸(노트 1-4): 지금 노트가 사는 가지를 나무가 표시하고, 목록이 읽은 줄보다 길면 「더 보기」 가 서며,
    /// 지금 노트가 읽은 줄 밖에 있으면 목록 끝에 따로 붙는다. 다 읽은 목록에 없는 노트는 붙이지 않는다.
    #[test]
    fn note_side_marks_the_home_branch_and_keeps_the_open_note_in_sight() {
        let row = |id: i64| {
            format!(r#"{{"id": {id}, "title": "줄 {id}", "excerpt": "", "tags": ["메모"], "day": "2026-10-27", "created_by": "user"}}"#)
        };
        let tree = r#"{"total": 9, "bot": 4, "pinned": 1, "loose": 3, "areas": [{"id": 20, "name": "집", "parent_id": null, "n": 5}],
                       "projects": [{"id": 7, "name": "가게 <b>", "subkind": "project", "n": 2, "areas": [20]}], "types": [], "today": [],
                       "tags": [{"tag": "메모", "n": 2}]}"#;
        let data = |look: &str, total: i64| {
            json::loads(&format!(
                r#"{{"today": "2026-12-20", "look": {look}, "tree": {tree}, "total": {total}, "items": [{}, {}]}}"#,
                row(1),
                row(2)
            ))
            .unwrap()
        };
        let it = json::loads(
            r#"{"id": 9, "title": "먼 <노트>", "tags": ["메모"], "day": "2025-01-05", "created_by": "user", "project_id": 7, "project": "가게 <b>",
                "areas": [{"id": 20, "name": "집", "link_id": null, "via": "가게 <b>", "parent": null}]}"#,
        )
        .unwrap();
        let (tags, owner) = (["메모".to_owned()], Value::str("user"));
        // 태그 목록에서 연 노트: 목록의 가지는 page, 노트가 사는 프로젝트는 location 이고 그 가지를 품은 영역이 펴진다
        let html = note_side(&data("{}", 120), &tags, None, &owner, "9", Some(&it), "/item/9").unwrap();
        assert!(html.contains(r#"href="/notes?tag=%EB%A9%94%EB%AA%A8" aria-current="page">"#), "{html}");
        assert!(
            html.contains(r#"<details data-k="a20" open>"#) && html.contains(r#"href="/notes?project=7" aria-current="location">"#),
            "{html}"
        );
        // 120줄 가운데 2줄을 읽었고 지금 노트는 그 밖이다
        assert_eq!(html.matches(r#"<li class="out">"#).count(), 1, "{html}");
        assert!(html.contains(r#"<a href="/item/9?in=tag%3A%EB%A9%94%EB%AA%A8" aria-current="true">먼 &lt;노트&gt;</a>"#), "{html}");
        assert!(
            html.ends_with(concat!(
                r#"</ul><p class="more"><a class="chip" href="/item/9?in=tag%3A%EB%A9%94%EB%AA%A8&amp;in=n%3A52">50개 더 보기</a> "#,
                r#"<span class="m">2/120개 표시</span></p></aside>"#
            )),
            "{html}"
        );
        // 다 읽은 목록에 없으면 그 목록의 노트가 아니다
        let html = note_side(&data("{}", 2), &tags, None, &owner, "9", Some(&it), "/item/9").unwrap();
        assert!(!html.contains(r#"class="out""#) && !html.contains(r#"aria-current="true""#), "{html}");
        // 사는 곳의 목록으로 열었으면(주소에 in 이 없을 때 화면이 그 조건으로 읽는다) 표시는 page 하나고, 머리는 그 프로젝트 이름이다
        let html = note_side(&data(r#"{"project": "7"}"#, 2), &[], None, &owner, "9", Some(&it), "/item/9").unwrap();
        assert!(html.contains(r#"href="/notes?project=7" aria-current="page">"#) && !html.contains("location"), "{html}");
        assert!(html.contains(r#"title="이 목록을 노트 화면에서 열기">가게 &lt;b&gt;<span class="c">2</span></a>"#), "{html}");
        // 그 목록이 곧 사는 곳이라는 표시(좁은 화면이 겹치는 빵부스러기를 숨긴다, 노트 1-7). 다른 목록(태그)에는 없다
        assert!(html.contains(r#"<aside class="nlist athome" "#), "{html}");
        let html = note_side(&data("{}", 2), &tags, None, &owner, "9", Some(&it), "/item/9").unwrap();
        assert!(html.contains(r#"<aside class="nlist" "#), "{html}");
    }

    /// 폰 세 단계(노트 1-7): 나무가 있으면 목록 위에 「목록 이름 수」 가 서고 나무 단계(#ntree)로 간다. 나무가 없으면 갈 곳이 없어 줄도 없다.
    #[test]
    fn notes_page_has_the_way_back_to_the_tree() {
        let page = |tree: &str, look: &str| {
            let data = json::loads(&format!(r#"{{"total": 3, "tags": [], "items": [], "look": {look}, "tree": {tree}}}"#)).unwrap();
            notes_page(&data, &[], None, &Value::Null).unwrap()
        };
        let tree = r#"{"total": 9, "bot": 4, "pinned": 1, "loose": 3, "areas": [{"id": 20, "name": "집 <b>", "parent_id": null, "n": 5}],
                       "projects": [], "types": [], "today": [], "tags": []}"#;
        let html = page(tree, r#"{"area": "20"}"#);
        assert!(
            html.contains(
                r##"</details><a class="nup" href="#ntree" title="나무로">집 &lt;b&gt;<span class="c">3</span></a><div class="sheet">"##
            ),
            "{html}"
        );
        assert!(page(tree, "{}").contains(r##"title="나무로">전체<span class="c">3</span></a>"##));
        let html = page("null", "{}");
        assert!(!html.contains("nup"), "{html}");
    }

    /// 사는 곳: 프로젝트(그 프로젝트의 영역이 앞), 없으면 바로 붙인 영역(작은 영역 먼저), 프로젝트 칸이 영역이면 그 영역, 다 없으면 정리 안 됨.
    /// 봇이 남긴 노트는 봇 글 목록으로 간다.
    #[test]
    fn note_home_and_crumb_follow_project_then_area() {
        let note = |rest: &str| json::loads(&format!(r#"{{"id": 9, "created_by": "user"{rest}}}"#)).unwrap();
        let owner = Value::str("user");
        let small = r#"{"id": 21, "name": "부엌 <b>", "link_id": 5, "via": null, "parent": {"id": 20, "name": "집"}}"#;
        let big = r#"{"id": 30, "name": "일터", "link_id": 6, "via": null, "parent": null}"#;
        let lent = r#"{"id": 20, "name": "집", "link_id": null, "via": "가게", "parent": null}"#;
        let home = |it: &Value| note_home(it, &owner).unwrap();
        let pair = |k: &'static str, v: &str| (k, v.to_owned());
        // 프로젝트에 산다. 바로 붙인 영역이 있어도 길은 프로젝트의 영역을 따른다
        let it = note(&format!(r#", "project_id": 7, "project": "가게", "areas": [{lent}, {big}]"#));
        assert_eq!(home(&it), [pair("project", "7")]);
        assert_eq!(
            crumb(&it, &owner).unwrap(),
            r#"<div class="crumb" role="navigation" aria-label="사는 곳"><a href="/notes?area=20">집</a><span class="m">&gt;</span><a href="/notes?project=7">가게</a></div>"#
        );
        // 영역만: 작은 영역이 먼저고 큰 영역이 앞에 선다
        let it = note(&format!(r#", "project_id": null, "areas": [{big}, {small}]"#));
        assert_eq!(home(&it), [pair("area", "21")]);
        assert_eq!(
            crumb(&it, &owner).unwrap(),
            r#"<div class="crumb" role="navigation" aria-label="사는 곳"><a href="/notes?area=20">집</a><span class="m">&gt;</span><a href="/notes?area=21">부엌 &lt;b&gt;</a></div>"#
        );
        // 프로젝트 칸이 영역을 가리키면 그 영역이다
        let it = note(
            r#", "project_id": 30, "project": "일터", "areas": [{"id": 30, "name": "일터", "link_id": null, "via": null, "parent": null}]"#,
        );
        assert_eq!(home(&it), [pair("area", "30")]);
        // 어디에도 없으면 정리 안 됨. 봇이 남긴 노트는 봇 글 목록으로
        let it = json::loads(r#"{"id": 9, "created_by": "mybot", "project_id": null, "areas": []}"#).unwrap();
        assert_eq!(home(&it), [pair("project", "0"), pair("who", "bot")]);
        assert_eq!(
            crumb(&it, &owner).unwrap(),
            r#"<div class="crumb" role="navigation" aria-label="사는 곳"><a href="/notes?project=0&amp;who=bot">정리 안 됨</a></div>"#
        );
        assert_eq!(note_home(&it, &Value::Null).unwrap(), [pair("project", "0")]);
    }

    /// 목록의 이름은 건 조건을 나무의 이름으로 읽는다.
    #[test]
    fn list_name_reads_the_condition() {
        let tree = json::loads(r#"{"areas": [{"id": 20, "name": "집"}], "projects": [{"id": 7, "name": "가게"}]}"#).unwrap();
        let tags = ["메모".to_owned()];
        assert_eq!(list_name(&tree, &[], None, &[], ""), "전체");
        assert_eq!(list_name(&tree, &[], None, &[], "bot"), "봇이 쓴 글");
        assert_eq!(list_name(&tree, &tags, None, &[("area", "20"), ("from", "2026-01-01")], "bot"), "메모, 집, 기간");
        assert_eq!(list_name(&tree, &[], Some("차"), &[("project", "7"), ("type", "레시피")], ""), "가게, 레시피, 찾기 '차'");
        assert_eq!(list_name(&tree, &[], None, &[("project", "0")], ""), "정리 안 됨");
        assert_eq!(list_name(&tree, &[], None, &[("project", "99"), ("area", "98")], ""), "프로젝트, 영역");
    }

    #[test]
    fn dangling_section_escapes_names_and_reuses_open() {
        let data = json::loads(
            r#"{"total":0,"tags":[],"items":[],"dangling":[
                {"name":"<b>없음</b>","n":3,"items":[{"id":7,"title":"</a><script>x"},{"id":8,"title":"둘째"}]}
            ]}"#,
        )
        .unwrap();
        let html = notes_page(&data, &[], None, &Value::Null).unwrap();
        let want = r#"<details class="dangle"><summary class="chip">끊긴 링크 1</summary><ul><li><a href="/open?name=%3Cb%3E%EC%97%86%EC%9D%8C%3C%2Fb%3E">&lt;b&gt;없음&lt;/b&gt;</a> <span class="m">3</span> <a href="/item/7">&lt;/a&gt;&lt;script&gt;x</a> <a href="/item/8">둘째</a> <span class="m">외 1</span></li></ul></details>"#;
        assert!(html.contains(want), "{html}");
        assert!(!html.contains("<b>"), "{html}");
        assert!(!html.contains("<script>"), "{html}");
    }

    #[test]
    fn dangling_hash_number_is_text_and_keeps_caller_links() {
        let data =
            json::loads(r##"{"total":0,"tags":[],"items":[],"dangling":[{"name":"#12345","n":1,"items":[{"id":7,"title":"부른 글"}]}]}"##)
                .unwrap();
        let html = notes_page(&data, &[], None, &Value::Null).unwrap();
        assert!(
            html.contains(r#"<li>#12345 <span class="m">1</span> <a href="/item/7">부른 글</a></li>"#) && !html.contains("open?name="),
            "{html}"
        );
    }

    fn section_page(refs: &[(i64, &str, &str)], body: &str) -> String {
        let refs: Vec<(i64, &str, &str, i64)> = refs.iter().map(|(id, title, r)| (*id, *title, *r, 5)).collect();
        sections_page(&refs, &[(5, "대상", &[body])])
    }

    /// 부른 줄은 (부른 노트, 그 제목, 원문, 대상), 대상은 (id, 제목, API 가 `/item` 처럼 나눈 쪽들).
    fn sections_page(refs: &[(i64, &str, &str, i64)], targets: &[(i64, &str, &[&str])]) -> String {
        let s = |v: &str| Value::str(v);
        let refs = refs
            .iter()
            .map(|(id, title, r, t)| {
                Value::dict([("id", Value::int(*id as i128)), ("title", s(title)), ("ref", s(r)), ("target", Value::int(*t as i128))])
            })
            .collect();
        let targets = targets
            .iter()
            .map(|(id, title, pages)| {
                Value::dict([
                    ("id", Value::int(*id as i128)),
                    ("title", s(title)),
                    ("kind", s("note")),
                    ("body_pages", Value::List(pages.iter().map(|p| s(p)).collect())),
                ])
            })
            .collect();
        let mut data =
            json::loads(r#"{"total":0,"tags":[],"items":[],"dangling":[{"name":"없는이름","n":1,"items":[{"id":9,"title":"아홉"}]}]}"#)
                .unwrap();
        if let Value::Dict(d) = &mut data {
            d.insert("sections".to_owned(), Value::dict([("refs", Value::List(refs)), ("targets", Value::List(targets))]));
        }
        notes_page(&data, &[], None, &Value::Null).unwrap()
    }

    fn shown(html: &str, r: &str) -> bool {
        html.contains(&format!(r#">{}</a> <span class="m">"#, e(r)))
    }

    /// 절은 어느 쪽에든 있으면 끊긴 것이 아니다(누르면 화면 JS 가 그 쪽으로 간다). 쪽마다 노트 화면과 같이 그려 id 를 매기므로
    /// 같은 제목이 다른 쪽에 또 있으면 둘 다 `같음` 이다(`같음-2` 는 없다). 이어 붙여 보이는 5쪽까지의 노트는 통째로 매긴다.
    #[test]
    fn dangling_sections_count_every_page() {
        let long: &[&str] = &["## 앞절", "가", "가", "## 뒤절", "가", "## 겹\n## 겹"];
        let twice: &[&str] = &["## 같음", "가", "## 같음", "가", "가", "가"];
        let joined: &[&str] = &["## 같음\n", "## 같음"];
        // 쪽은 화면 쪽(`seam_pages`)으로 다시 나뉜다. 쪽 끝이 줄 끝이 아니면 다음 쪽 글이 같은 줄로 이어진다
        let fence: &[&str] = &["## 앞\n```\n", "# 안\n```\n## 사이제목\n", "가\n", "가\n", "가\n", "가\n"];
        let refs = [
            (7, "부름", "뒤#뒤절", 1),
            (7, "부름", "뒤#앞절", 1),
            (7, "부름", "뒤#겹-2", 1),
            (7, "부름", "뒤#없음", 1),
            (7, "부름", "둘#같음", 2),
            (7, "부름", "둘#같음-2", 2),
            (7, "부름", "짧#같음-2", 3),
            (7, "부름", "울#사이제목", 4),
            (7, "부름", "울#안", 4),
        ];
        let html = sections_page(&refs, &[(1, "뒤", long), (2, "둘", twice), (3, "짧", joined), (4, "울", fence)]);
        for r in ["뒤#없음", "둘#같음-2", "울#안"] {
            assert!(shown(&html, r), "{r}: {html}");
        }
        for r in ["뒤#뒤절", "뒤#앞절", "뒤#겹-2", "둘#같음", "짧#같음-2", "울#사이제목"] {
            assert!(!shown(&html, r), "{r}: {html}");
        }
    }

    #[test]
    fn dangling_sections_check_same_note_links_against_the_caller() {
        let refs = [(7, "부름", "#없는절", 7), (7, "부름", "#있는절", 7), (7, "부름", "#12#없는절", 7)];
        let html = sections_page(&refs, &[(7, "부름", &["[[#없는절]] [[#있는절]]\n## 있는절"])]);
        assert!(html.contains(r#"<li><a href="/item/7">#없는절</a> <span class="m">1</span> <a href="/item/7">부름</a></li>"#), "{html}");
        assert!(shown(&html, "#12#없는절") && !shown(&html, "#있는절"), "{html}");
    }

    #[test]
    fn dangling_sections_sort_by_callers_like_names() {
        let refs = [(7, "가", "대상#가 없음", 5), (7, "가", "대상#하 없음", 5), (8, "나", "대상#하 없음", 5)];
        let html = sections_page(&refs, &[(5, "대상", &[""])]);
        let (a, b) = (html.find(">대상#하 없음<").unwrap(), html.find(">대상#가 없음<").unwrap());
        assert!(a < b, "{html}");
    }

    #[test]
    fn dangling_sections_follow_screen_heading_ids() {
        let body = "# 대상\n## 있는 절\n## 가나  다 & \"따옴\"?\n## 같음\n## 같음\n```\n# 울타리\n```\n## 소절";
        let have = ["대상#있는 절", "대상#가나 다 & \"따옴\"?", "대상#같음", "대상#같음-2", "대상#없음#소절", "대상", "대상#"];
        let miss = ["대상#같음-3", "대상#울타리", "대상#옛 제목", "대상#대상"];
        let refs: Vec<(i64, &str, &str)> = have.iter().chain(&miss).map(|r| (7, "부름", *r)).collect();
        let html = section_page(&refs, body);
        assert!(html.contains(r#"<summary class="chip">끊긴 링크 5</summary>"#), "{html}");
        assert!(html.contains(r#"<li><a href="/open?name=%EC%97%86%EB%8A%94%EC%9D%B4%EB%A6%84">없는이름</a>"#), "{html}");
        for r in miss {
            assert!(
                html.contains(&format!(r#"<li><a href="/item/5">{}</a> <span class="m">1</span> <a href="/item/7">부름</a></li>"#, e(r))),
                "{r}: {html}"
            );
        }
        for r in have {
            assert!(!html.contains(&format!(r#">{}</a> <span"#, e(r))), "{r}: {html}");
        }
    }

    #[test]
    fn dangling_sections_match_headings_with_leading_emoji() {
        let body = "# 대상\n## 🧼 개인 위생\n## ⚖\u{fe0f} 권리 및 클레임\n## 👨\u{200d}👩\u{200d}👧 가족\n## ③ 자금\n## 🍃 ' 차 ' 란?\n## 상담톡 ⭐";
        let have =
            ["대상#개인 위생", "대상#🧼 개인 위생", "대상#권리 및 클레임", "대상#⚖\u{fe0f} 권리 및 클레임", "대상#가족", "대상#③ 자금"];
        let miss = ["대상#자금", "대상#'차'란?", "대상#상담톡", "대상#옛 절"];
        let refs: Vec<(i64, &str, &str)> = have.iter().chain(&miss).map(|r| (7, "부름", *r)).collect();
        let html = section_page(&refs, body);
        assert!(html.contains(r#"<summary class="chip">끊긴 링크 5</summary>"#), "{html}");
        for r in miss {
            assert!(html.contains(&format!(r#">{}</a> <span class="m">1</span>"#, e(r))), "{r}: {html}");
        }
        for r in have {
            assert!(!html.contains(&format!(r#">{}</a> <span"#, e(r))), "{r}: {html}");
        }
    }

    #[test]
    fn dangling_sections_group_callers_and_escape() {
        let html = section_page(&[(7, "<i>부름</i>", "대상#<b>옛</b>"), (8, "또", "대상#<b>옛</b>")], "## 새 제목");
        let want = r#"<li><a href="/item/5">대상#&lt;b&gt;옛&lt;/b&gt;</a> <span class="m">2</span> <a href="/item/7">&lt;i&gt;부름&lt;/i&gt;</a> <a href="/item/8">또</a></li>"#;
        assert!(html.contains(want), "{html}");
        assert!(!html.contains("<b>") && !html.contains("<i>"), "{html}");
    }

    #[test]
    fn notes_page_hides_dangling_when_absent_or_empty() {
        let bare = json::loads(r#"{"total":0,"tags":[],"items":[]}"#).unwrap();
        let empty = json::loads(r#"{"total":0,"tags":[],"items":[],"dangling":[]}"#).unwrap();
        let bad = json::loads(r#"{"total":0,"tags":[],"items":[],"dangling":"nope","sections":"nope"}"#).unwrap();
        for data in [&bare, &empty, &bad] {
            let html = notes_page(data, &[], None, &Value::Null).unwrap();
            assert!(!html.contains("dangle"), "{html}");
            assert!(!html.contains("끊긴"), "{html}");
        }
    }

    #[test]
    fn similar_names_are_grouped_and_offered_for_merge() {
        let row = |tag: &str, n: i64, guarded: bool| {
            format!(r#"{{"tag": "{tag}", "n": {n}, "notes": {n}, "tasks": 0, "events": 0, "protected": {guarded}}}"#)
        };
        let rows = [
            row("감자", 9, false),
            row("2025", 9, false),
            row("2026", 9, false),
            row("카페", 5, false),
            row("Rust", 4, false),
            row("요리도구", 4, false),
            row("요리", 3, false),
            row("cat", 3, false),
            row("노래", 2, false),
            row("메모들", 2, false),
            row("일", 2, false),
            row("일정", 2, false),
            row("장마", 2, false),
            row("우산", 2, false),
            row("감지", 1, false),
            row("까페", 1, false),
            row("rust", 1, false),
            row("r-ust", 1, false),
            row("AI노래", 1, false),
            row("집요리", 1, false),
            row("cats", 1, false),
            row("cat-food", 1, false),
            row("메모", 1, true),
        ];
        let pairs = r#"[{"a": "우산", "b": "장마", "n": 2}, {"a": "없는 태그", "b": "장마", "n": 9}]"#;
        let data = json::loads(&format!(r#"{{"aliases": [], "ops": [], "pairs": {pairs}, "tags": [{}]}}"#, rows.join(","))).unwrap();
        let all = items(at(&data, "tags").unwrap()).unwrap();
        let pairs = items(at(&data, "pairs").unwrap()).unwrap();
        let names = |g: &TagGroup| (g.0, g.2.iter().map(|t| s_of(at(t, "tag").unwrap()).unwrap().to_owned()).collect::<Vec<_>>().join(","));
        let groups: Vec<(&str, String)> = similar_tags(all, pairs).unwrap().iter().map(names).collect();
        // 글자 하나 다른 「감자·감지」「카페·까페」, 숫자 이름, 한 글자 「일」, 낱말 안쪽 「cat·cats」는 묶지 않는다.
        // 많이 쓴 「요리도구」는 「요리」 묶음에 안 들어가고, 보호 태그는 품긴 쪽이어도 맨 앞(합칠 이름)이다
        assert_eq!(
            groups,
            [
                ("표기만 다름", "Rust,rust,r-ust".to_owned()),
                ("품는 이름", "요리,집요리".to_owned()),
                ("품는 이름", "cat,cat-food".to_owned()),
                ("품는 이름", "노래,AI노래".to_owned()),
                ("품는 이름", "메모,메모들".to_owned()),
                ("자주 같이 붙음", "장마,우산".to_owned()),
            ]
        );
        let html = tags_page(&data, &Value::Null, PAGE_ROWS).unwrap();
        assert!(html.contains(r#"id="similar"><h2>비슷한 이름 <span class="c">6</span>"#), "{html}");
        // 표기만 다른 묶음은 모두, 나머지는 맨 앞만 골라 둔다
        assert!(html.contains(r#"<input type="checkbox" name="t" value="r-ust" checked> r-ust</label>"#), "{html}");
        assert!(html.contains(r#"<input type="checkbox" name="t" value="노래" checked> 노래</label>"#), "{html}");
        assert!(html.contains(r#"<input type="checkbox" name="t" value="AI노래"> AI노래</label>"#), "{html}");
        assert_eq!(html.matches(r#"data-tag-go="look">합치기</button>"#).count(), 6, "{html}");
        assert!(html.contains(r##"href="/tags#similar""##), "{html}");
        // 거른 목록에는 묶음 카드가 없다
        assert!(!tags_page(&data, &Value::int(1), PAGE_ROWS).unwrap().contains(r#"id="similar""#));
        // `pairs`가 없는 옛 답도 그린다
        let old = json::loads(&format!(r#"{{"aliases": [], "ops": [], "tags": [{}]}}"#, rows.join(","))).unwrap();
        assert!(tags_page(&old, &Value::Null, PAGE_ROWS).unwrap().contains(r#"비슷한 이름 <span class="c">5</span>"#));
    }

    #[test]
    fn tags_page_shows_fifty_and_offers_more() {
        let tags: Vec<String> =
            (0..120).map(|i| format!(r#"{{"tag": "t{i}", "n": 1, "notes": 1, "tasks": 0, "events": 0, "protected": false}}"#)).collect();
        let data = json::loads(&format!(r#"{{"aliases": [], "ops": [], "tags": [{}]}}"#, tags.join(","))).unwrap();
        let html = tags_page(&data, &Value::int(4), PAGE_ROWS).unwrap();
        assert_eq!(html.matches(r#"name="t" value="#).count(), 50, "{html}");
        assert!(html.contains(r#"href="/tags?max=4&amp;n=100">50개 더 보기"#), "{html}");
        assert!(html.contains("50/120개 표시"), "{html}");
        let all = tags_page(&data, &Value::Null, 120).unwrap();
        assert!(!all.contains("더 보기</a>"), "{all}");
    }
}
