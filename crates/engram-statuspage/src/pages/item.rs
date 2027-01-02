//! 항목 페이지와 그 칸들.

use super::*;

fn has_link(it: &Value) -> R<bool> {
    let areas = get(it, "areas")?;
    if !truthy(areas) {
        return Ok(false);
    }
    for a in items(areas)? {
        if truthy(get(a, "link_id")?) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `project_a({"id": id, "name": name})`.
pub fn project_link(id: &Value, name: &Value) -> R<String> {
    if matches!(id, Value::Null) {
        return Ok(format!(r#"<a href="/inbox">{INBOX}</a>"#));
    }
    Ok(format!(r#"<a href="{}">{}</a>"#, e(&format!("/project/{}", str_of(id))), e(s_of(name)?)))
}

pub fn project_a(p: &Value) -> R<String> {
    let id = get(p, "id")?;
    if matches!(id, Value::Null) {
        return project_link(id, id);
    }
    project_link(id, at(p, "name")?)
}

pub fn kv(rows: &[String]) -> String {
    if rows.is_empty() { String::new() } else { format!(r#"<div class="kv">{}</div>"#, rows.concat()) }
}

/// 이름이 다섯 글자쯤인 칸 줄(`.kv.wide`). 이름 칸만 넓고 나머지는 [`kv`] 와 같다.
pub fn kv_wide(rows: &[String]) -> String {
    if rows.is_empty() { String::new() } else { format!(r#"<div class="kv wide">{}</div>"#, rows.concat()) }
}

pub fn link_li(x: &Value, arrow: &str) -> R<String> {
    Ok(format!("<li>{} {arrow} {}</li>", es(x, "label")?, link_row(x)?))
}

/// 연결이 이보다 많으면 종류별로 묶고, 묶음 하나가 이보다 길면 접어 둔다.
const LINK_FOLD: usize = 10;

/// 「연결」 카드. `tail` 은 목록 아래에 붙는 칸이다. 연결도 `tail` 도 없으면 카드를 내지 않는다(UI 규칙 5).
pub fn links_card(linked: &[(&Value, &'static str)], tail: &str) -> R<String> {
    if linked.is_empty() && tail.is_empty() {
        return Ok(String::new());
    }
    Ok(card("note", "연결", linked.len(), &(link_rows(linked)? + tail)))
}

/// 연결 목록. 연결이 `LINK_FOLD` 개를 넘으면 종류와 방향(「관련 ->」, 「언급됨 <-」)별로 묶고 묶음마다 수를 적는다. 긴 묶음은 접어 두고,
/// 위의 좁히기 칸(edit.js 가 편다)에 글자를 치면 맞는 줄만 남는다. 그보다 적으면 예전처럼 한 줄씩 나열한다.
pub fn link_rows(linked: &[(&Value, &'static str)]) -> R<String> {
    if linked.len() <= LINK_FOLD {
        return listed(linked, |xa| link_li(xa.0, xa.1), "연결이 없어요");
    }
    // 묶음의 이름은 그 방향의 연결 이름이다(DB links_of 의 label: 「본문 언급」과 「언급됨」). 순서는 받은 그대로(나가는 것 먼저, 종류순)
    let mut groups: IndexMap<(&str, &str), (String, Vec<String>)> = IndexMap::new();
    for (x, arrow) in linked {
        let group = groups.entry((arrow, s_of(at(x, "kind")?)?)).or_insert_with(|| (String::new(), Vec::new()));
        group.0 = es(x, "label")?;
        group.1.push(format!("<li>{}</li>", link_row(x)?));
    }
    let mut rows = r#"<input type="search" class="lfind" maxlength="100" autocomplete="off" placeholder="연결 검색" aria-label="연결 검색"><p class="m lnone" hidden>일치하는 연결이 없어요</p>"#.to_owned();
    for ((arrow, kind), (label, lis)) in &groups {
        // id 가 있어야 1분 새로 고침이 접고 편 것을 지킨다(refresh.js 의 details[id])
        rows += &format!(
            r#"<details class="lgrp" id="lg-{}-{}"{}><summary>{label} {arrow}<span class="m">{}</span></summary><ul>{}</ul></details>"#,
            if *arrow == "-&gt;" { "out" } else { "in" },
            e(kind),
            if lis.len() > LINK_FOLD { "" } else { " open" },
            lis.len(),
            lis.concat()
        );
    }
    Ok(rows)
}

/// 연결 줄 하나의 알맹이: 상대 항목, 종류와 날짜, 부른 블록.
fn link_row(x: &Value) -> R<String> {
    let it = at(x, "item")?;
    let kind = at(it, "kind")?;
    let target = if is(kind, "project") { project_link(at(it, "id")?, at(it, "title")?)? } else { item_a(it)? };
    // 들어오는 연결에는 상대 본문에서 이 항목을 부른 블록들(DB links_of 의 ctx, 앞 3곳)을 마크다운 표기를 뗀 글로 붙이고
    // 부른 [[ ]] 는 <mark> 로 칠한다. 더 있으면 "외 N곳"
    let mut ctx = String::new();
    if let Value::List(blocks) = get(x, "ctx")? {
        for b in blocks {
            let plain = backlink_block(b)?;
            if !plain.is_empty() {
                ctx += &format!(r#"<span class="ctx">{plain}</span>"#);
            }
        }
        if let Value::Int(all) = get(x, "ctx_count")?
            && let Ok(all) = all.parse::<usize>()
            && all > blocks.len()
            && !ctx.is_empty()
        {
            ctx += &format!(r#"<span class="ctxmore m">외 {}곳</span>"#, all - blocks.len());
        }
    }
    // 들어오는 연결(백링크)은 상대 항목의 날짜를 종류 옆에 적는다(DB links_of 의 day, 날짜 없는 항목에는 없다)
    let day = match get(x, "day")? {
        d @ Value::Str(_) => format!(" | {}", cli::md(d)?),
        _ => String::new(),
    };
    Ok(format!(r#"{target} <span class="m">{}{day}</span>{ctx}"#, cli::kind_word(kind)?))
}

/// 백링크 블록 하나(`{text, hits}`)를 줄마다 표기를 뗀 글로. 부른 자리(`hits`, 글자 위치)는 표식 글자로 감싸 표기를 뗀 뒤
/// `<mark>` 로 바꾼다. 표식이 짝이 안 맞거나 자리가 글 밖이면 칠하지 않고 글만 둔다.
fn backlink_block(b: &Value) -> R<String> {
    const OPEN: char = '\u{e000}';
    const SHUT: char = '\u{e001}';
    // 글이 없는 블록(옛 모양이나 깨진 값)은 화면 전체를 멈추지 않고 건너뛴다
    let Ok(Value::Str(text)) = get(b, "text") else { return Ok(String::new()) };
    let text: Vec<char> = text.chars().filter(|c| *c != OPEN && *c != SHUT).collect();
    let mut cut: Vec<(usize, char)> = Vec::new();
    if let Value::List(hits) = get(b, "hits")? {
        for h in hits {
            if let Value::List(r) = h
                && let [Value::Int(s), Value::Int(e)] = r.as_slice()
                && let (Ok(s), Ok(e)) = (s.parse::<usize>(), e.parse::<usize>())
                && s < e
                && e <= text.len()
            {
                cut.extend([(s, OPEN), (e, SHUT)]);
            }
        }
    }
    cut.sort_by_key(|(at, c)| (*at, *c == OPEN));
    let mut raw = String::new();
    let mut k = 0;
    for (i, c) in text.iter().enumerate() {
        while k < cut.len() && cut[k].0 == i {
            raw.push(cut[k].1);
            k += 1;
        }
        raw.push(*c);
    }
    raw.extend(cut[k..].iter().map(|x| x.1));
    let lines: Vec<String> =
        raw.split('\n').map(|l| mdhtml::plain_line(&mdhtml::wiki_plain(l))).filter(|l| !l.trim_matches([OPEN, SHUT]).is_empty()).collect();
    let plain = e(&lines.join("\n"));
    let mut depth = 0i32;
    let fair = plain.chars().all(|c| {
        depth += (c == OPEN) as i32 - (c == SHUT) as i32;
        (0..=1).contains(&depth)
    }) && depth == 0;
    Ok(if fair { plain.replace(OPEN, "<mark>").replace(SHUT, "</mark>") } else { plain.replace([OPEN, SHUT], "") })
}

/// 링크 미리보기(`/peek`)에 싣는 앞부분: 마크다운 블록(빈 줄로 나뉜 덩어리) 3개 또는 600자까지. 코드 울타리 안의 빈 줄은 블록을
/// 나누지 않는다. 한 블록이 아주 길면 1500자에서 줄 경계로 끊고, 첫 줄부터 1500자를 넘으면 그 줄을 1500자에서 자른다. 뒤에 글이 더 있으면 `true`.
pub(crate) fn peek_cut(text: &str) -> (String, bool) {
    const BLOCKS: usize = 3;
    const CHARS: usize = 600;
    const HARD: usize = 1500;
    let lines: Vec<&str> = text.lines().collect();
    let rest = |i: usize| lines[i..].iter().any(|l| !l.trim().is_empty());
    let (mut out, mut blocks, mut chars, mut inside) = (Vec::new(), 0, 0, false);
    let mut fence: Option<(char, usize)> = None;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        let mark = t.chars().next().filter(|c| *c == '`' || *c == '~').map(|c| (c, t.chars().take_while(|x| *x == c).count()));
        if fence.is_none() && line.trim().is_empty() {
            if inside {
                (blocks, inside) = (blocks + 1, false);
                if blocks >= BLOCKS || chars >= CHARS {
                    return (out.join("\n"), rest(i));
                }
            }
            continue;
        }
        let n = line.chars().count();
        if chars + n > HARD {
            if out.is_empty() {
                return (line.chars().take(HARD).collect(), true);
            }
            return (out.join("\n"), true);
        }
        match (fence, mark) {
            (None, Some((c, k))) if k >= 3 => fence = Some((c, k)),
            (Some((c, k)), Some((m, j))) if m == c && j >= k && t.trim_end().chars().all(|x| x == c) => fence = None,
            _ => {}
        }
        if !inside && blocks > 0 {
            out.push("");
        }
        out.push(line);
        (chars, inside) = (chars + n, true);
    }
    (out.join("\n"), false)
}

/// 링크 미리보기 칸의 HTML. 제목(그 항목으로 가는 링크)과 종류, 본문 앞부분을 화면 본문과 같은 마크다운 그리기(`mdhtml::render`)로.
/// 지운 노트·일정은 짧은 안내만 낸다(본문을 보이지 않는다). 글은 모두 이스케이프한 것이다.
pub fn peek_html(it: &Value, links: &Value) -> R<String> {
    // 노트·일정의 cancelled 는 휴지통(복원할 수 있는 삭제)이라 본문을 보이지 않는다. 할 일의 cancelled 는 「취소한 일」이라 본문을 보인다
    let kind = at(it, "kind")?;
    if is(at(it, "status")?, "cancelled") && (is(kind, "note") || is(kind, "event")) {
        return Ok(peek_note("지운 항목이에요"));
    }
    let id = id_of(it, "id")?;
    let raw = match get(it, "body")? {
        Value::Str(s) => s.as_str(),
        _ => "",
    };
    let (text, cut) = peek_cut(raw);
    let parts = get(it, "body_parts")?;
    let more = cut || (matches!(parts, Value::Int(_)) && num(parts)? > 1);
    let body = if text.trim().is_empty() {
        r#"<p class="m">본문이 없어요</p>"#.to_owned()
    } else {
        format!(r#"<div class="md">{}</div>"#, mdhtml::render(&text, Some(&wiki_targets(links)?), false, false, ""))
    };
    Ok(format!(
        r#"<div class="peekh"><a href="/item/{id}">{}</a><span class="m">{}</span></div>{body}{}"#,
        es(it, "title")?,
        cli::kind_word(kind)?,
        if more { format!(r#"<p class="m peekmore"><a href="/item/{id}">이어서 읽기</a></p>"#) } else { String::new() }
    ))
}

pub fn peek_note(say: &str) -> String {
    format!(r#"<p class="m">{}</p>"#, e(say))
}

pub fn shown_links<'a>(links: &'a Value, skip: &[&Value]) -> R<Vec<(&'a Value, &'static str)>> {
    let mut out = Vec::new();
    for (side, arrow) in [("out", "-&gt;"), ("in", "&lt;-")] {
        for x in items(at(links, side)?)? {
            let it = at(x, "item")?;
            if is(at(it, "status")?, "cancelled") {
                continue;
            }
            let id = at(it, "id")?;
            if !skip.iter().any(|s| same(s, id)) {
                out.push((x, arrow));
            }
        }
    }
    Ok(out)
}

pub fn wiki_targets(links: &Value) -> R<IndexMap<String, String>> {
    let mut found: IndexMap<String, IndexSet<(String, bool)>> = IndexMap::new();
    for (x, _) in shown_links(links, &[])? {
        let it = at(x, "item")?;
        let page = if is(at(it, "kind")?, "project") { "project" } else { "item" };
        let href = (format!("/{page}/{}", id_of(it, "id")?), is(at(it, "kind")?, "note"));
        found.entry(engram_core::nfc(s_of(at(it, "title")?)?)).or_default().insert(href.clone());
        // 별칭과 옛 제목(이름을 바꾸면 DB 가 별칭으로 남긴다)도 같은 곳으로 간다. 겹치면 DB 처럼 잇지 않는다
        if let Value::List(names) = get(it, "aliases")? {
            for name in names {
                found.entry(engram_core::nfc(s_of(name)?)).or_default().insert(href.clone());
            }
        }
    }
    // 프로젝트와 노트가 같은 이름이면 노트로, 노트가 없으면 프로젝트로 간다(DB 의 core.ref_pick 과 같은 규칙). 그 밖에 겹치면 잇지 않는다
    Ok(found
        .into_iter()
        .filter_map(|(title, hrefs)| {
            let project = |(href, _): &&(String, bool)| href.starts_with("/project/");
            let pick = match (hrefs.len(), hrefs.iter().filter(|h| h.1).count(), hrefs.iter().filter(project).count()) {
                (1, _, _) => hrefs.first(),
                (_, 1, 1..) => hrefs.iter().find(|h| h.1),
                (_, 0, 1) => hrefs.iter().find(project),
                _ => None,
            };
            pick.map(|(href, _)| (title, href.clone()))
        })
        .collect())
}

pub fn unlock_button(item_id: &Value) -> R<String> {
    Ok(format!(r#"<button type="button" class="unlock" data-id="{}">잠금 풀기</button>"#, int_of(item_id)?))
}

fn journal_li(it: &Value, owner: &Value) -> R<String> {
    let stamp = at(it, "occurred_at")?;
    let name = who_of(it, "created_by", "said_by", owner)?;
    let when = format!("{} {}", md10(stamp)?, cli::hm(stamp)?);
    Ok(format!(r#"<li class="wrow">{}{}</li>"#, item_a(it)?, wmeta(&[&when, s_of(&name)?])))
}

/// 할 일·프로젝트 페이지의 「작업일지 남기기」. 첫 줄이 제목, ⌘Enter(Ctrl+Enter)로 남긴다.
pub fn log_form(item_id: &Value) -> R<String> {
    Ok(format!(
        r#"<form class="log fields" data-id="{}"><textarea name="log" rows="3" maxlength="10000" placeholder="작업일지 남기기 | 첫 줄이 제목 | Cmd+Enter" aria-label="작업일지"></textarea><button class="pri">남기기</button>{SAID}</form>"#,
        int_of(item_id)?
    ))
}

pub fn item_page(it: &Value, links: &Value, journal: &Value, owner: &Value, choices: &Value) -> R<String> {
    let (st, kind) = (at(it, "status")?, at(it, "kind")?);
    let editable = is(kind, "task") || is(kind, "note") || is(kind, "event");
    // 작업일지(log)는 노트처럼 문서 모양으로 보이고 고친다(제목, 본문, 태그, 삭제). 고정과 공유는 노트만이다
    let doc = is(kind, "note") || is(kind, "log");
    let status = if is(st, "cancelled") && !is(kind, "task") {
        "삭제".to_owned()
    } else if matches!(st, Value::Null) || is(st, "active") {
        String::new()
    } else {
        cli::shown("status", st, Some(&Value::str("task")))?
    };
    let word = if is(kind, "note") { "" } else { cli::kind_word(kind)? };
    let by = who_of(it, "created_by", "said_by", owner)?;
    let day = at(it, "day")?;
    let mut label = if truthy(day) { day_label(s_of(day)?)? } else { String::new() };
    let last = get(it, "end_day")?;
    if is(kind, "event") && truthy(day) && truthy(last) && s_of(last)? > s_of(day)? {
        label = format!("{label} ~ {}", day_label(s_of(last)?)?);
    }
    // 반복 일정의 날짜는 첫 날짜다. 규칙을 옆에 적는다
    if is(kind, "event")
        && let Some(rule) = cli::repeat_of(it)?
    {
        label = format!("{label}부터 {}", cli::repeat_text(rule)?);
    }
    let by_text = if truthy(&by) { s_of(&by)? } else { "" };
    // 할 일은 노션 할 일 표처럼 담당을 적는다. 만든 이와 담당이 같으면 담당만 남긴다
    let owner_name = if is(kind, "task") { task_owner(it)? } else { String::new() };
    let by_text = if !owner_name.is_empty() && owner_name == by_text { "" } else { by_text };
    let owner_text = if owner_name.is_empty() { String::new() } else { format!("담당 {owner_name}") };
    let meta: IndexSet<&str> =
        [word, status.as_str(), label.as_str(), by_text, owner_text.as_str()].into_iter().filter(|x| !x.is_empty()).collect();
    let meta = meta.into_iter().collect::<Vec<_>>().join(" | ");
    let pid = at(it, "project_id")?;
    let project = if truthy(pid) {
        format!(r#" <span class="m">프로젝트</span> {}"#, project_link(pid, at(it, "project")?)?)
    } else {
        String::new()
    };
    let project = if is(kind, "task") { project + &task_results(it)? } else { project };
    let (id, n, parts) = (str_of(at(it, "id")?), num(at(it, "body_part")?)?, num(at(it, "body_parts")?)?);
    let back = if n > 1 { format!(r#"<a href="/item/{id}?part={}">이전 페이지</a>"#, n - 1) } else { String::new() };
    let forth = if n < parts { format!(r#"<a href="/item/{id}?part={}">다음 페이지</a>"#, n + 1) } else { String::new() };
    let page_no = format!("{n}/{parts}쪽");
    let skip: Vec<&Value> = if truthy(journal) { items(journal)?.iter().map(|j| at(j, "id")).collect::<R<_>>()? } else { Vec::new() };
    let linked = shown_links(links, &skip)?;
    let raw = at(it, "body")?;
    let seam = match engram_cli::render::get_key(it, "body_seam")? {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    };
    // 노트 본문 첫 줄 「# 제목」이 위 제목과 같으면 읽기 모양에서는 빼서 제목이 한 번만 보이게 한다(고치는 칸에는 그대로 있다)
    let shown_raw = match raw {
        Value::Str(t) if is(kind, "note") && n <= 1 => Value::Str(mdhtml::without_title_line(t, s_of(at(it, "title")?)?).into_owned()),
        _ => raw.clone(),
    };
    let raw = &shown_raw;
    // 맨 바깥 제목에는 id 가 붙고(`[[노트#절]]`), 제목이 셋 이상인 한 쪽짜리 본문은 위에 목차를 둔다
    let (inner, heads) = if str_or(raw).trim().is_empty() {
        (String::new(), Vec::new())
    } else {
        // 화면 쪽(`body_seam`)은 홀로 그린다. API 쪽은 앞 쪽에서 열린 울타리를 짐작한다
        mdhtml::render_doc(s_of(raw)?, Some(&wiki_targets(links)?), n > 1 && seam != Some(true), n < parts)
    };
    let toc = if parts == 1 { toc_box(&heads) } else { String::new() };
    let body =
        if inner.is_empty() { r#"<p class="m">본문이 없어요</p>"#.to_owned() } else { format!(r#"<div class="md">{inner}</div>"#) };
    // 쪽 경계를 못 맞춘 쪽(API 쪽 그대로)은 이웃 쪽과 글이 빠지거나 겹칠 수 있다
    let seamfail = if seam == Some(false) {
        r#"<p class="m seamfail">본문을 끝까지 불러오지 못했어요. 새로고침해 주세요</p>"#
    } else {
        ""
    };
    let body = format!("{seamfail}{body}");
    // 쪽 넘김 줄. 주소의 `#절` 이 이 쪽에 없으면 edit.js 가 이 줄을 보고 그 절이 있는 쪽으로 간다(`/heads`)
    let turn = if parts > 1 { format!(r#"<p class="turn">{}</p>"#, some_of(&[&back, &page_no, &forth], " ")) } else { String::new() };
    let note_whole = doc && whole_body(it)?;
    // 고치는 칸의 읽기 모양은 할 일 상자를 누를 수 있다. 상자가 원문 줄 번호를 들고, 누르면 그 줄만 바꿔 본문을 저장한다
    let live =
        if note_whole && !inner.is_empty() { mdhtml::render_live_doc(s_of(raw)?, Some(&wiki_targets(links)?)).0 } else { String::new() };
    if doc {
        let summary = format!(
            r#"<span class="m">{}</span>{}{}{project}"#,
            e(&meta),
            tag_links(items(at(it, "tags")?)?, is(kind, "note"), by_bot(it, owner)?)?,
            area_names(it, choices)?
        );
        let read = if inner.is_empty() { String::new() } else { format!(r#"{seamfail}<div class="md">{inner}</div>{turn}"#) };
        // 미연결 언급은 고칠 수 있는 노트 화면에서만(누르면 남의 본문을 고친다). 연결 카드 안 맨 아래에 접어 두고 열 때 읽는다(edit.js)
        let unlinked = if editable && is(kind, "note") { umen_box(int_of(at(it, "id")?)?) } else { String::new() };
        let links = links_card(&linked, &unlinked)?;
        // 노트는 제목 위에 사는 곳(빵부스러기)이 선다. 작업일지는 노트 목록에 없는 항목이라 없다
        let crumb = if is(kind, "note") { crumb(it, owner)? } else { String::new() };
        return Ok(crumb + &note_doc(it, choices, &live, &summary, &toc, &read, &links)?);
    }
    // 할 일·일정 본문도 읽기 모양은 그린 글이다(누르면 원문 칸이 열린다)
    let shown_body = if note_whole {
        &live
    } else if whole_body(it)? {
        &inner
    } else {
        ""
    };
    let form = if editable { iedit_form(it, choices, shown_body)? } else { String::new() };
    let titled = !form.is_empty();
    let show_body = form.is_empty() || !whole_body(it)?;
    let mut blocks = Vec::new();
    if !form.is_empty() {
        blocks.push(form);
    }
    if show_body {
        blocks.push(card("note", "본문", "", &(toc.clone() + &body + &turn)));
    }
    if !matches!(journal, Value::Null) {
        // 비었으면 적는 칸만 둔다
        let rows = items(journal)?;
        let list = if rows.is_empty() { String::new() } else { listed(rows, |j| journal_li(j, owner), "")? };
        blocks.push(card("journal", "작업일지", cli::len(journal)?, &(log_form(at(it, "id")?)? + &list)));
    }
    blocks.push(links_card(&linked, "")?);
    // 지우는 단추는 맨 아래 한 줄. 할 일의 완료·취소는 주 단추라 제목 밑에 둔다
    let (top, tail) = if !editable {
        (String::new(), String::new())
    } else if is(kind, "task") {
        (item_acts(it)?, wipe_box(at(it, "id")?, "task")?)
    } else {
        (String::new(), item_acts(it)? + &wipe_box(at(it, "id")?, s_of(kind)?)?)
    };
    let tail = if tail.is_empty() { tail } else { format!(r#"<div class="tail">{tail}</div>"#) };
    // 고치는 칸이 있으면 큰 제목이 곧 제목 칸이다. 정보 칸의 제목 줄은 숨겨 두고, 제목을 누르면 열린다(edit.js).
    let heading = if titled {
        format!(r#"<h1 class="ttl" tabindex="0" role="button" aria-label="제목 수정">{}</h1>"#, es(it, "title")?)
    } else {
        format!("<h1>{}</h1>", es(it, "title")?)
    };
    Ok(format!(
        r#"{}<p><span class="m">{}</span>{}{project}</p>{}{top}<div class="sheet">{}</div>{tail}"#,
        heading,
        e(&meta),
        tag_links(items(at(it, "tags")?)?, false, false)?,
        area_box(it, choices)?,
        blocks.concat()
    ))
}

/// 할 일의 담당(노션 할 일 표의 담당 칸). 잡은 이(`assignee`)이고, 아무도 안 잡았으면 작업판 일을 맡긴 곳(작업 칸 `for`)이다.
fn task_owner(it: &Value) -> R<String> {
    let who = str_or(get(it, "assignee")?);
    if !who.is_empty() {
        return Ok(who);
    }
    Ok(match get(it, "props")? {
        props @ Value::Dict(_) => str_or(get(props, "for")?),
        _ => String::new(),
    })
}

/// 할 일 머리 줄의 결과(노션 할 일 표의 결과 칸). 작업 칸의 PR 과 결과 주소를 짧은 이름 링크로 잇는다. 둘 다 없으면 빈 글이다.
fn task_results(it: &Value) -> R<String> {
    let Value::Dict(props) = get(it, "props")? else { return Ok(String::new()) };
    let links: Vec<String> = ["pr", "result"]
        .iter()
        .filter_map(|k| props.get(*k).map(str_of))
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
        .map(|url| format!(r#"<a href="{}" rel="noreferrer">{}</a>"#, e(&url), e(&super::feed::url_name(&url))))
        .collect();
    Ok(if links.is_empty() { String::new() } else { format!(r#" <span class="m">결과</span> {}"#, links.join(" ")) })
}

/// 미연결 언급 칸. 이 노트의 제목이나 별칭을 링크 없이 글로만 적은 항목을 연 때 읽어 보이고(edit.js), "연결"로 그 자리를 [[이름]] 으로 바꾼다.
fn umen_box(id: impl Display) -> String {
    let row = r#"<li><div class="uhead"><span class="sk w2"></span><span class="sk but"></span></div><span class="ctx"><span class="sk w3"></span></span></li>"#;
    format!(
        r#"<details class="umen" data-id="{id}"><summary>링크 없는 언급</summary><ul class="wait" aria-label="불러오는 중">{row}{row}</ul><ul></ul><p class="said" role="status"></p></details>"#
    )
}

/// 본문 위 목차(공용 `details.toc`). 맨 바깥 제목이 셋 이상일 때만. 가장 얕은 제목이 1단이고 깊을수록 들여 쓴다(3단까지).
fn toc_box(heads: &[mdhtml::Head]) -> String {
    if heads.len() < 3 {
        return String::new();
    }
    let top = heads.iter().map(|h| h.level).min().unwrap_or(1);
    let rows: String = heads
        .iter()
        .map(|h| format!(r##"<li class="t{}"><a href="#{}">{}</a></li>"##, (h.level - top).min(2) + 1, e(&h.id), e(&h.text)))
        .collect();
    format!(
        r#"<details class="toc"><summary>{}목차<span class="m">{}</span></summary><ol>{rows}</ol></details>"#,
        icon("list"),
        heads.len()
    )
}

const NO_VAL: &str = r#"<button type="button" class="val empty">없음</button>"#;

/// 지금 값을 보여 주는 단추. 누르면 곁의 칸이 열리고, 칸을 벗어나면 저장한다.
pub fn val(text: &str) -> String {
    if text.is_empty() { NO_VAL.to_owned() } else { format!(r#"<button type="button" class="val">{}</button>"#, e(text)) }
}

/// 고치는 칸의 줄들. 값 없는 줄은 그리지 않고 끝의 한 줄(`.adds`)에 모아 「+ 이름」 칩으로 보인다(page.css). 누르면 그 칸이 열린다.
pub fn field_rows(rows: Vec<String>) -> String {
    let (adds, rows): (Vec<_>, Vec<_>) = rows.into_iter().partition(|r| r.contains(NO_VAL));
    let adds = if adds.is_empty() { String::new() } else { format!(r#"<div class="adds">{}</div>"#, adds.concat()) };
    rows.concat() + &adds
}

pub fn day_val(day: &Value) -> R<String> {
    Ok(if truthy(day) { format!("{}({})", cli::md(day)?, weekday(s_of(day)?)?) } else { String::new() })
}

/// 「기록 지우기」와 「완전 삭제」. 먼저 미리 보기로 지울 것을 보이고, 완전 삭제는 제목을 똑같이 입력해야 지운다.
/// 완전 삭제는 기록 지우기와 떨어진 자기 줄(.danger)에 둔다.
pub fn wipe_box(item_id: &Value, kind: &str) -> R<String> {
    Ok(format!(
        r#"<div class="wipe" data-id="{}" data-kind="{}"><button type="button" data-wipe="clear">기록 지우기</button><div class="danger"><button type="button" class="bad" data-wipe="purge">완전 삭제</button><span class="m">되돌릴 수 없음 | 제목 입력 필요</span></div><div class="ask" hidden></div>{SAID}</div>"#,
        int_of(item_id)?,
        e(kind)
    ))
}

/// 노트 더보기 메뉴에 넣는 `wipe_box`. 줄마다 단추 하나이고 무엇을 지우는지 한 줄 설명이 단추 안에 붙는다.
fn wipe_rows(item_id: &Value, kind: &str) -> R<String> {
    Ok(format!(
        r#"<div class="wipe" data-id="{}" data-kind="{}"><button type="button" data-wipe="clear">기록 지우기<small>변경 기록만 지움 | {}는 남음</small></button><div class="danger"><button type="button" class="bad" data-wipe="purge">완전 삭제<small>되돌릴 수 없음 | 제목 입력 필요</small></button></div><div class="ask" hidden></div>{SAID}</div>"#,
        int_of(item_id)?,
        e(kind),
        if kind == "log" { "작업일지" } else { "노트" }
    ))
}

/// 메뉴 줄의 한 줄 설명. 노트를 지우는 「삭제」에만 붙는다.
fn act_hint(op: &str) -> &'static str {
    if op == "drop" { "<small>목록에서 숨김 | 복원 가능</small>" } else { "" }
}

/// 노트를 목록 맨 위에 두는 태그. `core.note_list`(076)가 이 태그를 본다.
pub const PIN_TAG: &str = "고정";

/// 항목 페이지 제목 아래 단추. 할 일은 완료·취소·다시 열기, 노트·일정은 삭제·복원. 누른 뒤에는 「되돌리기」가 잠깐 뜬다.
fn item_acts(it: &Value) -> R<String> {
    item_acts_in(it, false)
}

/// `menu` 면 노트 더보기 메뉴에 넣는 모양이다(단추 안에 한 줄 설명).
fn item_acts_in(it: &Value, menu: bool) -> R<String> {
    // 판을 모르면 덮어쓸 수 있어 단추를 그리지 않는다
    if matches!(get(it, "version")?, Value::Null) {
        return Ok(String::new());
    }
    let s = at(it, "status")?;
    let shut = is(s, "cancelled");
    let mut acts = Vec::new();
    if is(at(it, "kind")?, "task") {
        acts.push(if is(s, "done") || shut { ("reopen", "다시 열기") } else { ("done", "완료") });
        if !shut {
            acts.push(("drop", "할 일 취소"));
        }
    } else {
        acts.push(if shut { ("restore", "복원") } else { ("drop", "삭제") });
    }
    // 노트는 목록 맨 위에 고정할 수 있다(태그 「고정」). 지운 노트에는 두지 않는다
    if is(at(it, "kind")?, "note") && !shut {
        let pinned = items(at(it, "tags")?)?.iter().any(|t| is(t, PIN_TAG));
        acts.insert(0, if pinned { ("unpin", "고정 해제") } else { ("pin", "고정") });
    }
    let buttons: String = acts
        .iter()
        .map(|(op, label)| format!(r#"<button type="button" data-iop="{op}">{label}{}</button>"#, if menu { act_hint(op) } else { "" }))
        .collect();
    Ok(format!(
        r#"<div class="iacts" data-id="{}" data-version="{}" data-kind="{}">{buttons}{SAID}</div>"#,
        id_of(it, "id")?,
        id_of(it, "version")?,
        es(it, "kind")?
    ))
}

/// 영역 칸의 줄. 고를 수 있는 영역과 지금 붙은 영역을 합친다. link_id 가 없는 켠 줄은 프로젝트에서 따라와 못 뗀다.
/// 줄마다 큰 영역 id(`up`, 없으면 null)와 그 영역에 든 할 일 수(`uses`, 고르기 목록이 센 todo, blocked, done, cancelled 의 합)를 싣는다.
pub fn area_rows(it: &Value, choices: &Value) -> R<Vec<Value>> {
    let areas = get(it, "areas")?;
    let mut now: IndexMap<String, &Value> = IndexMap::new();
    if truthy(areas) {
        for a in items(areas)? {
            now.insert(str_of(at(a, "id")?), a);
        }
    }
    let mut names: IndexMap<String, (&Value, &Value)> = IndexMap::new();
    let mut uses: IndexMap<String, i128> = IndexMap::new();
    for c in items(choices)? {
        if is(at(c, "subkind")?, "area") {
            names.insert(str_of(at(c, "id")?), (at(c, "id")?, at(c, "name")?));
            let mut n = 0;
            for k in ["todo", "blocked", "done", "cancelled"] {
                n += int_get(c, k, 0)?;
            }
            uses.insert(str_of(at(c, "id")?), n);
        }
    }
    for (k, a) in &now {
        let id = at(a, "id")?;
        let name = at(a, "name")?;
        match names.get_mut(k) {
            Some(slot) => slot.1 = name,
            None => {
                names.insert(k.clone(), (id, name));
            }
        }
    }
    // 작은 영역은 「큰 > 작은」 한 칩이다(화면은 키보드 글자만, keyboard_chars.rs). 큰 영역 이름은 붙은 영역의 parent(areas_of)나 고르기 목록의 parent_id 에서 찾는다
    let mut ups: IndexMap<String, String> = IndexMap::new();
    for c in items(choices)? {
        let up = get(c, "parent_id")?;
        if truthy(up) {
            ups.insert(str_of(at(c, "id")?), str_of(up));
        }
    }
    let named = |k: &str| -> R<Option<String>> {
        Ok(match names.get(k) {
            Some((_, n)) => Some(s_of(n)?.to_owned()),
            None => None,
        })
    };
    let mut labels: IndexMap<String, String> = IndexMap::new();
    let (mut owns, mut up_ids): (IndexMap<String, Option<String>>, IndexMap<String, Option<String>>) = (IndexMap::new(), IndexMap::new());
    for (k, (_, name)) in &names {
        let (parent, up) = match now.get(k) {
            Some(a) if truthy(get(a, "parent")?) => {
                let p = at(a, "parent")?;
                let up = if truthy(get(p, "id")?) { Some(str_of(at(p, "id")?)) } else { ups.get(k).cloned() };
                (Some(s_of(at(p, "name")?)?.to_owned()), up)
            }
            _ => match ups.get(k) {
                Some(up) => (named(up)?, Some(up.clone())),
                None => (None, None),
            },
        };
        let name = s_of(name)?;
        labels.insert(k.clone(), parent.as_ref().map_or_else(|| name.to_owned(), |p| format!("{p} > {name}")));
        owns.insert(k.clone(), parent.map(|_| name.to_owned()));
        up_ids.insert(k.clone(), up);
    }
    let rows = sort_keyed(names.iter().collect::<Vec<_>>(), |x| Ok(labels[x.0].clone()))?;
    rows.iter()
        .map(|(k, (id, _))| {
            let (link, via) = match now.get(*k) {
                Some(a) => (get(a, "link_id")?.clone(), get(a, "via")?.clone()),
                None => (Value::Null, Value::Null),
            };
            Ok(Value::dict([
                ("id", (*id).clone()),
                ("name", Value::str(&labels[*k])),
                // 작은 영역이면 제 이름만(큰 영역 칩 바로 뒤에 설 때 칩에는 「> 작은」만 쓴다, area_box)
                ("own", owns[*k].as_deref().map_or(Value::Null, Value::str)),
                ("up", up_ids[*k].as_deref().map_or(Value::Null, Value::str)),
                ("uses", Value::int(uses.get(*k).copied().unwrap_or(0))),
                ("link_id", link),
                ("via", via),
                ("on", Value::Bool(now.contains_key(*k))),
            ]))
        })
        .collect()
}

/// 작은 영역의 제 이름. 칩은 큰 영역 순으로 서므로(「큰 > 작은」 이름순) 작은 영역이 제 큰 영역 묶음 바로 뒤에 서면
/// 그 묶음에 붙고 제 이름만 쓴다(`up` 은 지금 묶음의 큰 영역 이름). 아니면 None 이고 「큰 > 작은」 그대로 새 묶음이 된다.
fn sub_of<'a>(a: &'a Value, up: Option<&str>) -> R<Option<&'a str>> {
    let own = get(a, "own")?;
    let (Some(up), true) = (up, truthy(own)) else { return Ok(None) };
    let own = s_of(own)?;
    Ok((s_of(at(a, "name")?)? == format!("{up} > {own}")).then_some(own))
}

/// 영역 칸 줄에 먼저 세우는 후보 수. 붙지 않은 영역이 이보다 하나 많을 때까지는 다 세우고 고르는 칸을 두지 않는다(2027-01-01).
pub const AREA_HINTS: usize = 4;

/// 영역 칸. 「저장」과 따로 누를 때마다 바로 붙이고 뗀다(화면 저장 한 번은 API 호출 한 번이다).
/// 큰 영역과 그 작은 영역은 붙은 칩 한 묶음(`.agrp`)이다. 작은 영역 칩은 제 이름만 보이고 읽어 주는 이름은 「큰 > 작은」이다.
/// 폰에서 칩 줄이 늘지 않게 한다(2026-12-18).
/// 영역이 많으면(2027-01-01, 큰 영역마다 작은 영역이 펼쳐져 50개 가까이 한 번에 보였다) 줄에는 붙은 영역과 후보(`area_hints`)만 세우고
/// 나머지는 「영역 추가」가 줄 아래로 펴는 고르는 칸(`area_panel`)에서 고른다. 할 일 목록의 고치기 칸도 이 HTML 을 그대로 받는다(edit_form 의 area_box).
pub fn area_box(it: &Value, choices: &Value) -> R<String> {
    let rows = area_rows(it, choices)?;
    if rows.is_empty() {
        return Ok(String::new());
    }
    let id = id_of(it, "id")?;
    let mut on = Vec::new();
    for a in &rows {
        if truthy(at(a, "on")?) {
            on.push(a);
        }
    }
    let (shown, panel) = if rows.len() - on.len() <= AREA_HINTS + 1 {
        (area_chips(&rows.iter().collect::<Vec<_>>())?, String::new())
    } else {
        let mut chips = area_chips(&on)?;
        chips.extend(area_chips(&area_hints(it, &rows)?)?);
        chips.push(format!(
            r#"<button type="button" class="aadd" aria-expanded="false" aria-controls="ap-{id}">영역 추가{}</button>"#,
            icon("chevron-down")
        ));
        (chips, area_panel(&id, &rows)?)
    };
    Ok(format!(
        r#"<div class="areas" data-id="{id}"><span class="m">영역</span> {} <span class="said" role="status"></span>{panel}</div>"#,
        shown.join(" ")
    ))
}

/// 영역 단추 하나. 칩 줄과 고르는 칸이 같은 단추라 누르면 어디서든 바로 붙고 뗀다(edit.js 의 area). `text` 는 HTML 이다.
fn area_button(a: &Value, text: &str, label: Option<&str>) -> R<String> {
    let (link_id, on, via) = (at(a, "link_id")?, truthy(at(a, "on")?), at(a, "via")?);
    let linked = truthy(link_id);
    let link = if linked { format!(r#" data-link="{}""#, int_of(link_id)?) } else { String::new() };
    let shut = if on && !linked { " disabled" } else { "" };
    let hint = if truthy(via) { format!(r#" title="{} 프로젝트에서 이어받음""#, e(s_of(via)?)) } else { String::new() };
    let label = label.map_or_else(String::new, |l| format!(r#" aria-label="{}""#, e(l)));
    Ok(format!(
        r#"<button type="button" class="area" data-area="{}"{link} aria-pressed="{on}"{shut}{hint}{label}>{text}</button>"#,
        id_of(a, "id")?
    ))
}

/// 칩 줄의 묶음들. 큰 영역 칩 바로 뒤에 선 그 작은 영역 칩은 같은 묶음에 붙고 제 이름만 쓴다(`sub_of`).
fn area_chips(rows: &[&Value]) -> R<Vec<String>> {
    let (mut groups, mut up): (Vec<String>, Option<String>) = (Vec::new(), None);
    for a in rows {
        let full = s_of(at(a, "name")?)?.to_owned();
        let own = sub_of(a, up.as_deref())?;
        let chip = area_button(a, &e(own.unwrap_or(&full)), own.map(|_| full.as_str()))?;
        match (own, groups.last_mut()) {
            (Some(_), Some(g)) => *g += &chip,
            _ => {
                groups.push(chip);
                up = Some(full);
            }
        }
    }
    Ok(groups.iter().map(|g| format!(r#"<span class="agrp">{g}</span>"#)).collect())
}

/// 이름 맞추기에서 흔해서 뜻을 가르지 못하는 말. 영역 이름에 이런 말만 겹치면 후보로 세우지 않는다.
const AREA_PLAIN_WORDS: [&str; 9] = ["기록", "정리", "방법", "준비", "생각", "관리", "메모", "공부", "지식"];

/// 제목에 영역 이름이 들었나. 이름 통째나 이름의 첫 낱말(끝의 「과」「와」는 떼고, 흔한 말은 빼고)이 들면 든 것이다.
/// 둘 다 2글자 이상이어야 한다(「집」이 「집중」에 걸리지 않게).
/// 영역 이름은 「주제 + 흔한 말」(「식단 기록」, 「여행 준비」)이 많아 뒤 낱말로 맞추면 엉뚱한 영역이 걸린다(「소설 초안」과 「보고서 초안」).
fn title_has(title: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    if name.chars().count() >= 2 && title.contains(&name) {
        return true;
    }
    let Some(w) = name.split(|c: char| c.is_whitespace() || "(),/".contains(c)).find(|w| !w.is_empty()) else { return false };
    let w = match w.strip_suffix('과').or_else(|| w.strip_suffix('와')) {
        Some(s) if s.chars().count() >= 2 => s,
        _ => w,
    };
    w.chars().count() >= 2 && !AREA_PLAIN_WORDS.contains(&w) && title.contains(w)
}

/// 줄에 먼저 세울 후보. 붙지 않은 영역 가운데 `AREA_HINTS` 개까지 이름순으로 돌려준다. 고르는 순서는
/// 제목에 영역 이름이 든 것, 붙은 영역과 같은 큰 영역 아래 작은 영역, 할 일이 많이 든 것이다. 작은 영역을 거느린 큰 영역의 할 일 수는
/// 작은 영역 것을 다 합친 값이라 수로는 뽑지 않는다. 어느 근거도 없는 영역은 세우지 않는다(지금 있는 자료만 쓴다: DB, API 변경 없음).
fn area_hints<'a>(it: &Value, rows: &'a [Value]) -> R<Vec<&'a Value>> {
    let title = str_or(get(it, if truthy(get(it, "title")?) { "title" } else { "name" })?).to_lowercase();
    // near = 붙은 영역과 붙은 작은 영역의 큰 영역. 그 아래 작은 영역(붙은 것의 형제)이 둘째 근거다
    let (mut on, mut near, mut ups) = (IndexSet::new(), IndexSet::new(), IndexSet::new());
    for a in rows {
        let up = get(a, "up")?;
        if truthy(at(a, "on")?) {
            on.insert(str_of(at(a, "id")?));
            near.insert(str_of(at(a, "id")?));
            if truthy(up) {
                near.insert(str_of(up));
            }
        }
        if truthy(up) {
            ups.insert(str_of(up));
        }
    }
    let mut scored = Vec::new();
    for (n, a) in rows.iter().enumerate() {
        let id = str_of(at(a, "id")?);
        if on.contains(&id) {
            continue;
        }
        let own = get(a, "own")?;
        let name = if truthy(own) { s_of(own)? } else { s_of(at(a, "name")?)? };
        let up = get(a, "up")?;
        let uses = num(at(a, "uses")?)?;
        let score = if title_has(&title, name) {
            3
        } else if truthy(up) && near.contains(&str_of(up)) {
            2
        } else if uses > 0 && !ups.contains(&id) {
            1
        } else {
            0
        };
        if score > 0 {
            scored.push((Reverse(score), Reverse(uses), n));
        }
    }
    scored.sort();
    let mut picked: Vec<usize> = scored.iter().take(AREA_HINTS).map(|x| x.2).collect();
    picked.sort_unstable();
    Ok(picked.into_iter().map(|n| &rows[n]).collect())
}

/// 영역 고르는 칸. 「영역 추가」를 누르면 칩 줄 아래로 펴진다(모달 없이, 오른쪽 패널 없이). 맨 위 찾기 칸에 이름 일부를 치면
/// 맞는 영역만 남고(edit.js), 비우면 큰 영역 목록이다. 작은 영역을 거느린 큰 영역은 접힌 묶음이고, 펴면 큰 영역 자신이 맨 위 줄이다.
/// 줄은 칩과 같은 `button.area` 라 줄 전체를 누르면 바로 붙고 뗀다. 묶음 id 가 있어야 1분 새로 고침이 접고 편 것을 지킨다.
/// 목록에는 늘 클래스를 단다(카드 안 클래스 없는 목록은 줄마다 밑줄이 그어진다, page.css).
fn area_panel(id: &str, rows: &[Value]) -> R<String> {
    let mut keys = IndexSet::new();
    for a in rows {
        keys.insert(str_of(at(a, "id")?));
    }
    let mut kids: IndexMap<String, Vec<&Value>> = IndexMap::new();
    let mut tops = Vec::new();
    for a in rows {
        let up = get(a, "up")?;
        if truthy(up) && keys.contains(&str_of(up)) {
            kids.entry(str_of(up)).or_default().push(a);
        } else {
            tops.push(a);
        }
    }
    let mut lis = String::new();
    for a in tops {
        let (aid, full) = (str_of(at(a, "id")?), s_of(at(a, "name")?)?);
        let Some(subs) = kids.get(&aid) else {
            lis += &format!("<li>{}</li>", area_button(a, &e(full), Some(full))?);
            continue;
        };
        let mut inner = format!("<li>{}</li>", area_button(a, &format!(r#"{}<span class="m">큰 영역</span>"#, e(full)), Some(full))?);
        for s in subs {
            let own = get(s, "own")?;
            let text = if truthy(own) { s_of(own)? } else { s_of(at(s, "name")?)? };
            inner += &format!("<li>{}</li>", area_button(s, &e(text), Some(s_of(at(s, "name")?)?))?);
        }
        lis += &format!(
            r#"<li><details class="abig" id="ab-{id}-{aid}"><summary>{}</summary><ul class="asub">{inner}</ul></details></li>"#,
            e(full)
        );
    }
    Ok(format!(
        r#"<div class="apanel" id="ap-{id}" hidden><div class="apbox"><input type="search" class="afind" maxlength="100" autocomplete="off" placeholder="영역 검색" aria-label="영역 검색"><p class="m anone" hidden>일치하는 영역이 없어요</p><ul class="alist">{lis}</ul></div></div>"#
    ))
}

/// 할 일 「고치기」의 프로젝트 칸. 처음에는 숨겨 둔다.
pub fn project_select(it: &Value, choices: &Value) -> R<String> {
    Ok(format!(r#"<select name="project_id" hidden>{}</select>"#, project_options(it, choices)?))
}

/// 프로젝트 고르기의 선택지. 인박스와 종류별 묶음. 지금 든 프로젝트가 목록에 없으면 끝에 더한다.
/// 서랍 묶음은 목록에 서랍이 있을 때(노트의 고르기 칸)만 선다.
pub fn project_options(it: &Value, choices: &Value) -> R<String> {
    let now = get(it, "project_id")?;
    let list = items(choices)?;
    let pick = |v: &Value| if same(v, now) { " selected" } else { "" };
    let mut groups = String::new();
    for k in NOTE_HOMES {
        let mut got = Vec::new();
        for c in list {
            if is(at(c, "subkind")?, k) {
                got.push(c);
            }
        }
        if !got.is_empty() {
            let word = cli::subkind_word(&Value::str(k))?;
            groups += &format!(r#"<optgroup label="{}">"#, e(word));
            for c in got {
                groups += &format!(r#"<option value="{}"{}>{}</option>"#, id_of(c, "id")?, pick(at(c, "id")?), es(c, "name")?);
            }
            groups += "</optgroup>";
        }
    }
    let mut shown = false;
    for c in list {
        let sub = at(c, "subkind")?;
        shown |= NOTE_HOMES.iter().any(|k| is(sub, k)) && same(at(c, "id")?, now);
    }
    let stray = if matches!(now, Value::Null) || shown {
        String::new()
    } else {
        format!(r#"<option value="{}" selected>{}</option>"#, int_of(now)?, es_or(get(it, "project")?)?)
    };
    // 프로젝트에서 따라온 영역은 프로젝트를 빼면 같이 빠진다
    let label = if has_link(it)? { NO_HOME } else { INBOX };
    Ok(format!(r#"<option value=""{}>{label}</option>{groups}{stray}"#, pick(&Value::Null)))
}

/// 일정의 시간대 칸. 시작·끝 시각이 어느 곳의 시각인지 고른다. 처음 값은 집 시간대(서울)이고 값을 두지 않는다.
/// 목록에 없는 이름(기기가 알려 준 곳)은 그 이름 그대로 한 줄 더한다. 기기가 있는 곳은 zone.js 가 목록에 더한다.
fn zone_row(it: &Value) -> R<String> {
    let now = match get(it, "tz")? {
        Value::Str(z) if z != zone::HOME && zone::shaped(z) => z.as_str(),
        _ => "",
    };
    let pick = |on: bool| if on { " selected" } else { "" };
    let mut options = format!(r#"<option value=""{}>{}</option>"#, pick(now.is_empty()), zone::word(zone::HOME));
    for (name, word) in zone::ZONES {
        options += &format!(r#"<option value="{name}"{}>{word}</option>"#, pick(now == name));
    }
    if !now.is_empty() && !zone::ZONES.iter().any(|z| z.0 == now) {
        options += &format!(r#"<option value="{now}" selected>{}</option>"#, e(&zone::word(now)));
    }
    let shown = zone::word(if now.is_empty() { zone::HOME } else { now });
    Ok(format!(r#"<label>시간대 {}<select name="tz" hidden>{options}</select></label>"#, val(&shown)))
}

/// 일정과 할 일의 반복 칸. 「매주 월·수 · 12/31까지」처럼 한 줄로 쓰고 비우면 한 번짜리 일정이다(읽기는 `repeat::parse`).
/// 「이 날만」 뺀 날이 있으면 그 아래에 날마다 되살리는 단추를 둔다(edit.js 의 occ, op unskip).
fn repeat_rows(it: &Value) -> R<String> {
    let rule = cli::repeat_of(it)?;
    let text = match rule {
        Some(r) => cli::repeat_text(r)?,
        None => String::new(),
    };
    let mut out = format!(
        r#"<label>반복 {}<input type="text" name="repeat" maxlength="{}" value="{}" placeholder="매주 월수 | 12/31까지" hidden></label>"#,
        val(&text),
        crate::repeat::TEXT_MAX,
        e(&text)
    );
    let skipped = rule.map(crate::repeat::skipped).unwrap_or_default();
    if !skipped.is_empty() {
        let id = id_of(it, "id")?;
        let mut keys = String::new();
        for d in &skipped {
            keys += &format!(
                r#" <button type="button" data-occ="unskip" data-id="{id}" data-day="{}">{} 복원</button>"#,
                e(d),
                e(&day_val(&Value::str(d))?)
            );
        }
        out += &format!(r#"<div class="occ"><span class="m">제외한 날</span>{keys}<p class="occsaid" role="status"></p></div>"#);
    }
    Ok(out)
}

pub fn whole_body(it: &Value) -> R<bool> {
    let parts = cli::get_key(it, "body_parts")?;
    if !parts.is_none_or(|p| same(p, &Value::int(1))) {
        return Ok(false);
    }
    let most = if is(at(it, "kind")?, "note") || is(at(it, "kind")?, "log") { crate::edits::NOTE_MAX } else { crate::edits::LOG_MAX };
    Ok(chars(&text_or(at(it, "body")?, "")?) <= most)
}

/// 할 일·노트·일정의 칸. 값을 누르면 그 칸만 열리고 칸을 벗어나면 그 칸만 저장한다. 쪽으로 나뉘거나 1만 자(노트는 4만 자)를 넘는 본문은 화면에서 고치지 않는다.
/// 할 일은 날짜(비우면 날짜 없음)와 프로젝트도 고치고 set 으로, 노트·일정은 iset 으로 보낸다. 노트의 본문은 읽기 모양(body)을 눌러서 고친다.
pub fn iedit_form(it: &Value, choices: &Value, body: &str) -> R<String> {
    let Some(b) = iedit_bits(it, choices, body)? else {
        return Ok(String::new());
    };
    let kind = at(it, "kind")?;
    let k = if is(kind, "note") {
        "note"
    } else if is(kind, "task") {
        "task"
    } else {
        "event"
    };
    let info = card(k, "정보", "", &(b.title + &b.rows + &b.long + SAID));
    let cell = if b.cell.is_empty() { String::new() } else { card("note", "본문", "", &b.cell) };
    Ok(format!("{}{info}{cell}</form>", b.open))
}

/// 고치는 칸의 조각. 정보 카드(할 일·일정)와 문서형 노트가 같은 칸을 다르게 놓는다.
struct Bits {
    open: String,
    title: String,
    rows: String,
    long: String,
    cell: String,
}

fn iedit_bits(it: &Value, choices: &Value, body: &str) -> R<Option<Bits>> {
    // 판을 모르면 덮어쓸 수 있어 칸을 그리지 않는다
    if matches!(get(it, "version")?, Value::Null) {
        return Ok(None);
    }
    let kind = at(it, "kind")?;
    let (task, note, event, whole) = (is(kind, "task"), is(kind, "note") || is(kind, "log"), is(kind, "event"), whole_body(it)?);
    let title = s_of(at(it, "title")?)?;
    let title = format!(
        r#"<label class="ttl" hidden>제목 {}<input type="text" name="title" maxlength="200" value="{}" hidden></label>"#,
        val(title),
        e(title)
    );
    let mut rows = Vec::new();
    if task || event {
        let day = at(it, "day")?;
        let input = if task { clearable("day", day)? } else { format!(r#"<input type="date" name="day" value="{}" hidden>"#, es_or(day)?) };
        rows.push(format!("<label>날짜 {}{input}</label>", val(&day_val(day)?)));
    }
    // 반복 할 일: 끝내면 다음 회차 할 일이 생긴다. 글은 일정의 반복 칸과 같다
    if task {
        rows.push(repeat_rows(it)?);
    }
    if event {
        // 끝 날짜가 없거나 날짜와 같으면 하루 일정이다. 비우면 하루 일정으로 돌아간다
        let last = get(it, "end_day")?;
        rows.push(format!("<label>끝 날짜 {}{}</label>", val(&day_val(last)?), clearable("end_day", last)?));
        for (label, name, key) in [("시작", "starts", "starts_at"), ("끝", "ends", "ends_at")] {
            let cut = head5(get(it, key)?)?;
            rows.push(format!(r#"<label>{label} {}<input type="time" name="{name}" value="{}" hidden></label>"#, val(&cut), e(&cut)));
        }
        rows.push(repeat_rows(it)?);
        rows.push(zone_row(it)?);
    }
    if task {
        let project = get(it, "project")?;
        let name = if truthy(project) {
            s_of(project)?
        } else if has_link(it)? {
            NO_HOME
        } else {
            INBOX
        };
        rows.push(format!("<label>프로젝트 {}{}</label>", val(name), project_select(it, choices)?));
    }
    // 막힌 일만 종류를 고른다. 값은 작업 칸 kind 이고 없으면 그냥 막힘이다
    if task && is(get(it, "status")?, "blocked") {
        let props = get(it, "props")?;
        let now = if matches!(props, Value::Dict(_)) { str_or(get(props, "kind")?) } else { String::new() };
        let mut options = String::new();
        let mut shown = "막힘";
        for (value, word) in [("", "막힘"), ("hold", "보류"), ("decision", "결정 대기")] {
            let picked = now == value;
            if picked {
                shown = word;
            }
            options += &format!(r#"<option value="{value}"{}>{word}</option>"#, if picked { " selected" } else { "" });
        }
        rows.push(format!(r#"<label>막힘 종류 {}<select name="wkind" hidden>{options}</select></label>"#, val(shown)));
    }
    let long = if whole { String::new() } else { format!(r#"<p class="m">{}</p>"#, e(LONG_BODY)) };
    // 할 일·일정의 본문은 정보 표 밖 「본문」 카드에 노트 본문 모양으로 둔다(2026-12-17). 빈 본문만 표의 한 줄로 남아 「+ 본문」 칩이 된다(page.css)
    let mut cell = String::new();
    if whole && !note {
        let raw = text_or(at(it, "body")?, "")?;
        let tid = format!("ibody-{}", e(&str_of(at(it, "id")?)));
        // 글 칸의 첫 줄바꿈은 브라우저가 버린다. 하나 더 넣어 본문 맨 앞 빈 줄을 지킨다
        let area = format!(r#"<textarea id="{tid}" name="body" rows="5" maxlength="10000" hidden>{}{}</textarea>"#, '\n', e(&raw));
        if body.is_empty() {
            // label 의 대상을 원문 칸으로 못박는다
            rows.push(format!(r#"<label for="{tid}">본문 {}{area}</label>"#, val(&raw)));
        } else {
            // 그린 본문은 노트처럼 `.val.md` 다. 저장하면 edit.js 가 새로 그린 것으로 갈아 끼운다
            cell = format!(r#"<div class="val md" tabindex="0" role="button" aria-label="본문 수정">{body}</div>{area}"#);
        }
    }
    let tags = joined(at(it, "tags")?, ", ")?;
    rows.push(format!(
        r#"<label>태그 {}<input type="text" name="tag_list" maxlength="400" value="{}" placeholder="쉼표로 구분" hidden></label>"#,
        val(&tags),
        e(&tags)
    ));
    // 빈 본문은 빈 본문 안내 대신 쓰는 칸을 바로 연다. 읽기 모양은 숨긴 채 두어 저장 뒤에 갈아 끼울 자리로 쓴다
    if note && whole {
        let (v, t) = if body.is_empty() { (r#" empty" hidden"#, "") } else { (r#"""#, " hidden") };
        cell = format!(
            r#"<div class="val md{v} tabindex="0" role="button" aria-label="본문 수정">{}</div><textarea name="body" rows="16" maxlength="{}" placeholder="{}"{t}>{}</textarea>"#,
            if body.is_empty() { WRITE_HERE } else { body },
            crate::edits::NOTE_MAX,
            WRITE_HINT,
            format_args!("\n{}", es_or(at(it, "body")?)?)
        );
    }
    let op = if task { r#" data-op="set""# } else { "" };
    let open = format!(
        r#"<form class="iedit{} fields" data-id="{}" data-version="{}"{op}>"#,
        if note { " doc" } else { "" },
        id_of(it, "id")?,
        id_of(it, "version")?
    );
    Ok(Some(Bits { open, title, rows: field_rows(rows), long, cell }))
}

/// 빈 본문의 읽기 모양(쓰는 칸을 닫았을 때)과 쓰는 칸의 안내.
const WRITE_HERE: &str = "눌러서 쓰기 시작";
const WRITE_HINT: &str = "여기에 쓰기 시작 | [[ 로 연결 | / 로 명령";

/// 노트 한 건은 카드 없이 문서 한 칼럼이다. 제목 → 속성 한 줄(누르면 펼침) → 본문 → 연결.
/// 삭제·기록 지우기·완전 삭제는 제목 옆 「⋯」 메뉴로 모은다. 메뉴는 한 줄에 하나씩이고, 지우는 셋은 「지우기」 아래에 모여 한 줄 설명이 붙는다.
fn note_doc(it: &Value, choices: &Value, live: &str, summary: &str, toc: &str, read: &str, links: &str) -> R<String> {
    let id = at(it, "id")?;
    let bits = iedit_bits(it, choices, live)?;
    let areas = area_box(it, choices)?;
    let props =
        |rows: &str| format!(r#"<details class="props"><summary>{summary}</summary><div class="pbox">{areas}{rows}</div></details>"#);
    let doc = match &bits {
        Some(b) => {
            let shown = if b.cell.is_empty() { read.to_owned() } else { format!(r#"<div class="docbody">{}</div>"#, b.cell) };
            format!("{}{}{SAID}{}{shown}{}</form>", b.open, b.title, b.long, rail(&(props(&b.rows) + toc + links)))
        }
        None => {
            (if read.is_empty() { r#"<p class="m">본문이 없어요</p>"#.to_owned() } else { read.to_owned() })
                + &rail(&(props("") + toc + links))
        }
    };
    // 옛 판은 본문이 바뀐 판의 목록이다. 누르면 그때 글을 보고 되돌릴 수 있다
    // 「인쇄」는 홈 화면 웹 앱처럼 브라우저 메뉴가 없는 곳에서도 종이·PDF 로 낼 수 있게 둔다(인쇄 모양은 print.css)
    // 「공유」는 줄 아래 공유 칸을 연다(edit.js 의 share). 링크 목록은 칸을 열 때 주인 기기에서만 받는다
    let kind = s_of(at(it, "kind")?)?;
    let shareable = kind == "note";
    // 「다른 노트에 붙이기」: 살아 있는 메모(태그 「메모」)를 다른 노트 끝에 붙이고 메모는 휴지통으로 보낸다(edit.js 의 napp). 누르면 줄 아래 찾기 칸이 열린다
    let memo =
        shareable && bits.is_some() && !is(at(it, "status")?, "cancelled") && items(at(it, "tags")?)?.iter().any(|t| is(t, NOTE_CHIPS[0]));
    let acts = format!(
        r#"<a class="olds" href="/item/{}?old=0">버전 관리</a><button type="button" class="print">인쇄</button>{}{}{}"#,
        int_of(id)?,
        if shareable { r#"<button type="button" class="shr">공유</button>"# } else { "" },
        if shareable { gets(int_of(id)?) } else { String::new() },
        if memo { r#"<button type="button" class="napp">다른 노트에 붙이기</button>"# } else { "" }
    ) + r#"<span class="h">지우기</span>"#
        + &item_acts_in(it, true)?
        + &wipe_rows(id, kind)?;
    let more = icon("ellipsis");
    let heading = if bits.is_some() {
        format!(r#"<h1 class="ttl" tabindex="0" role="button" aria-label="제목 수정">{}</h1>"#, es(it, "title")?)
    } else {
        format!("<h1>{}</h1>", es(it, "title")?)
    };
    // 통째로 고칠 수 있는 노트는 한 화면 편집기(/item/<id>/edit)로도 연다. 본문을 눌러 그 자리에서 고치는 것은 그대로다
    let full = if bits.as_ref().is_some_and(|b| !b.cell.is_empty()) && kind == "note" {
        format!(r#"<a class="nedit" href="/item/{}/edit" title="편집기에서 수정">편집기</a>"#, int_of(id)?)
    } else {
        String::new()
    };
    let share = if shareable { share_panel(int_of(id)?) } else { String::new() };
    let append = if memo {
        panel(
            "napp fields",
            "다른 노트에 붙이기",
            "",
            &format!(
                r#"<input type="text" class="nappq" maxlength="200" autocomplete="off" placeholder="붙일 노트 이름" aria-label="붙일 노트 검색"><ul class="nappl"></ul>{SAID}"#
            ),
        )
    } else {
        String::new()
    };
    // 받은 줄 함: 받는 링크로 들어온 줄을 본문 아래에 바로 보인다. 줄은 주인 기기에서만 읽어 와 글자로 채운다(edit.js 의 inbox)
    let inbox =
        if shareable { format!(r#"<div class="inbox" id="inbox" data-item="{}" hidden></div>"#, int_of(id)?) } else { String::new() };
    Ok(format!(
        r#"<div class="dochead">{heading}{full}<details class="dmenu"><summary aria-label="더보기" title="더보기">{more}</summary><div class="menu">{acts}</div></details></div>{share}{append}<div class="sheet doc">{doc}{inbox}</div>"#
    ))
}

/// ⋯ 메뉴의 「파일로 받기」 한 줄(`/item/<id>/export`, note_export.rs). 누르면 바로 내려받는다. 주인 기기가 아니면 서버가 거절한다.
fn gets(id: impl Display) -> String {
    let links: String = [("docx", "워드"), ("pdf", "PDF"), ("epub", "EPUB"), ("txt", "txt"), ("md", "md")]
        .iter()
        .map(|(f, word)| format!(r#"<a href="/item/{id}/export?format={f}">{word}</a>"#))
        .collect();
    format!(r#"<p class="gets"><span>파일로 받기</span>{links}</p>"#)
}

/// 곁 칸(공용 `aside.rail`, 넓은 화면 2026-12-15). 1200px 부터 화면 오른쪽 끝에 붙은 칸이고(편집기 옆 칸과 같은 폭, 같은 접기),
/// 그보다 좁으면 칸이 풀려 속성과 목차는 본문 위, 나머지는 본문 아래로 간다(page.css 의 `.rail`). 속성 칸의 입력이 고치는 폼에 들어 있어야 해서 폼 안 끝에 둔다.
fn rail(inner: &str) -> String {
    format!(r#"<aside class="rail" id="rail" aria-label="노트 정보">{inner}</aside>"#)
}

/// 다 그린 노트 화면의 곁 칸 끝에 칸 하나(`extra`, 이미 그린 조각)를 더한다. 곁 칸이 없으면 그대로다.
/// 곁 칸 안은 이스케이프한 글이라 첫 `</aside>` 가 곁 칸의 끝이다.
pub fn rail_add(page: &str, extra: &str) -> String {
    let Some(start) = page.find(r#"<aside class="rail" id="rail""#) else { return page.to_owned() };
    match page[start..].find("</aside>") {
        Some(end) => format!("{}{extra}{}", &page[..start + end], &page[start + end..]),
        None => page.to_owned(),
    }
}

/// 공유 기간 고르개의 값과 이름. 값은 API 의 days 다(0 은 끝나지 않음). 처음 고른 값은 7일이다.
const SHARE_DAYS: [(&str, &str); 4] = [("1", "1일"), ("7", "7일"), ("30", "30일"), ("0", "끝나지 않음")];

/// 노트 공유 칸(공용 `panel`). 기간을 골라 링크를 만들면 그 링크를 보이고, 아래에 이 노트의 링크 목록이 온다. 줄마다 열어 본 횟수와 링크 복사·다시 내보내기·끊기 단추가 있다.
fn share_panel(id: impl Display) -> String {
    let days: String = SHARE_DAYS
        .iter()
        .map(|(v, name)| format!(r#"<option value="{v}"{}>{name}</option>"#, if *v == "7" { " selected" } else { "" }))
        .collect();
    // 종류를 「받는 링크」로 바꾸면 칸 정의(.sform)가 열린다(edit.js). 칸 줄은 노트 첫 표의 머리 줄에서 채운다
    let body = format!(
        r#"<div class="skind"><label>종류 <select name="kind"><option value="read" selected>읽는 링크</option><option value="form">받는 링크</option></select></label></div><p class="m sread">링크를 아는 사람은 누구나 읽을 수 있어요. 연결한 노트와 첨부 파일은 보이지 않아요. 노트를 수정하면 '다시 내보내기'를 눌러야 링크에 반영돼요.</p><div class="sform" hidden><p class="m">받은 사람이 로그인 없이 아래 칸을 채워 보내요. 노트의 글은 보이지 않고, 보낸 내용은 본문 아래에 모여요.</p><div class="stype"><label>받을 곳 <select name="stype"><option value="" selected>이 노트의 표</option></select></label></div><p class="m stq" hidden></p><ul class="sflds"></ul><button type="button" class="sfadd">칸 추가</button></div><div class="snew"><label>기간 <select name="days">{days}</select></label><label class="scmt"><input type="checkbox" name="cmt"> 글 끝에서 의견 받기</label><button type="button" class="pri smake">링크 만들기</button></div><div class="sgot" hidden>{}</div><p class="said" role="status"></p><ul class="irows slist" hidden></ul>"#,
        copy_row("공유 링크")
    );
    panel("share fields", "공유 링크", &format!(r#" data-item="{id}""#), &body)
}

/// 속성 줄에 보일 붙은 영역 이름.
fn area_names(it: &Value, choices: &Value) -> R<String> {
    let mut out = String::new();
    for a in area_rows(it, choices)? {
        if truthy(at(&a, "on")?) {
            out += &format!(r#" <span class="ar">{}</span>"#, es(&a, "name")?);
        }
    }
    Ok(out)
}

/// 비울 수 있는 날짜 칸. 휴대폰 날짜 고르개에는 비우는 단추가 없을 때가 있어 「비우기」를 곁에 둔다.
pub fn clearable(name: &str, day: &Value) -> R<String> {
    Ok(format!(
        r#"<span class="dayf" hidden><input type="date" name="{name}" value="{}"><button type="button" class="clear">비우기</button></span>"#,
        es_or(day)?
    ))
}

/// 버전 목록에서 한 줄로 묶는 폭(초). 같은 사람이 이 안에 이어 쓴 판은 접는다.
const VER_FOLD_SECS: i64 = 600;

/// 노트의 옛 판(2026-11-27). 본문이 바뀐 판의 목록과, 고른 판(`shown`)의 그때 글이다. 읽기만 하고 「이 판으로 되돌리기」만 쓴다.
/// 되돌리면 지금 글 위에 새 판이 하나 더 생기므로 지금 글도 목록에 남는다. `shown` 의 `version` 이 지금 본문의 판이면 단추가 없다.
/// `cmp` 는 `/item/version/compare` 의 답이다(주소의 `cmp=1`). 있으면 그때 글 대신 지금 글과의 줄 비교를 보인다(2026-11-29).
/// 판을 고르면 목록은 카드(`.card`)로 들어가 1200px 이상에서 오른쪽 칸에 서고, 그 아래 폭에서는 글 밑으로 펼친다(page.css 의 `.sheet.doc>.card`).
pub fn old_page(id: &str, versions: &Value, shown: Option<&Value>, cmp: Option<&Value>, owner: &Value) -> R<String> {
    let rows = items(versions)?;
    let newest = rows.first().map(|r| at(r, "version")).transpose()?;
    let picked = shown.map(|s| at(s, "version")).transpose()?;
    let who = |r: &Value| -> R<String> {
        let actor = at(r, "actor")?;
        Ok(if same(actor, owner) { "나".to_owned() } else { e(&str_of(actor)) })
    };
    let row = |r: &Value| -> R<String> {
        let v = at(r, "version")?;
        let on = picked.is_some_and(|p| same(p, v));
        Ok(format!(
            r#"<li{}><a href="/item/{id}?old={n}"{}>버전 {n}</a> <span class="m">{} | {} | {}자</span>{}</li>"#,
            if on { r#" class="on""# } else { "" },
            if on { r#" aria-current="true""# } else { "" },
            e(&short_time(at(r, "at")?)?),
            who(r)?,
            int_of(at(r, "chars")?)?,
            if newest.is_some_and(|x| same(x, v)) { r#" <span class="tag">지금</span>"# } else { "" },
            n = int_of(v)?
        ))
    };
    // 묶어 보기(노트 4-2): 같은 사람이 10분 안에 이어 쓴 판은 가장 새 판만 줄로 두고 나머지는 그 아래에 접는다(자동 저장이 판을 자주 만든다).
    // 화면에서만 묶는다. 기록은 그대로라 펴면 다 보이고, 고른 판이 접힌 쪽에 있으면 펴 둔다
    let stamp = |r: &Value| at(r, "at").ok().and_then(|t| s_of(t).ok()).and_then(crate::date::parse_stamp).map(|t| t.0.micros);
    let (mut list, mut i) = (String::new(), 0);
    while i < rows.len() {
        let (head, t0) = (&rows[i], stamp(&rows[i]));
        let mut j = i + 1;
        while j < rows.len()
            && same(at(&rows[j], "actor")?, at(head, "actor")?)
            && t0.zip(stamp(&rows[j])).is_some_and(|(a, b)| (a - b).abs() <= VER_FOLD_SECS * 1_000_000)
        {
            j += 1;
        }
        list += &row(head)?;
        if j > i + 1 {
            let (mut folded, mut open) = (String::new(), false);
            for r in &rows[i + 1..j] {
                folded += &row(r)?;
                open |= picked.is_some_and(|p| same(p, at(r, "version").unwrap_or(&Value::Null)));
            }
            list += &format!(
                r#"<li class="vmore"><details{}><summary>10분 안에 이어 쓴 버전 {}개</summary><ul class="log vers">{folded}</ul></details></li>"#,
                if open { " open" } else { "" },
                j - i - 1
            );
        }
        i = j;
    }
    let list = if list.is_empty() {
        r#"<p class="m">남은 버전이 없어요</p>"#.to_owned()
    } else {
        format!(r#"<ul class="log vers">{list}</ul>"#)
    };
    let Some(s) = shown else {
        return Ok(format!(r#"<p class="m"><a href="/item/{id}">지금 글로</a></p><div class="sheet doc olds">{list}</div>"#));
    };
    let (v, now) = (int_of(at(s, "version")?)?, int_of(at(s, "current")?)?);
    let current = newest.is_some_and(|x| same(x, at(s, "version").unwrap_or(&Value::Null)));
    let raw = s_of(at(s, "body")?)?;
    let cmp = cmp.filter(|_| !current);
    let text = match cmp {
        Some(c) => old_compare(raw, c, &v)?,
        None if raw.is_empty() => r#"<p class="m">본문이 없어요</p>"#.to_owned(),
        None => format!(r#"<div class="md">{}</div>"#, mdhtml::render(raw, None, false, false, "")),
    };
    let (act, seg) = if current {
        (r#"<span class="m">지금 글이에요</span>"#.to_owned(), String::new())
    } else {
        let tab = |on: bool, href: String, name: &str| {
            format!(r#"<a href="{href}"{}>{name}</a>"#, if on { r#" class="on" aria-current="page""# } else { "" })
        };
        (
            format!(r#"<button type="button" data-iop="back" data-to="{v}">이 버전으로 되돌리기</button>"#),
            format!(
                r#"<div class="seg" role="group" aria-label="보기">{}{}</div>"#,
                tab(cmp.is_none(), format!("/item/{id}?old={v}"), "읽기"),
                tab(cmp.is_some(), format!("/item/{id}?old={v}&amp;cmp=1"), "지금 글과 비교")
            ),
        )
    };
    Ok(format!(
        r#"<p class="m"><a href="/item/{id}">지금 글로</a></p><div class="sheet doc olds" data-id="{id}" data-version="{now}" data-kind="note"><div class="oldhead"><span class="m">버전 {v} | {} | {}</span>{act}</div>{seg}{SAID}{text}{}</div>"#,
        e(&short_time(at(s, "at")?)?),
        who(s)?,
        rail(&format!(r#"<div class="card"><h2>버전 목록</h2>{list}</div>"#)),
    ))
}

/// 옛 판과 지금 글의 줄 비교. 왼쪽이 그때 글(`then`), 오른쪽이 지금 글이다. 같은 글은 양쪽에 같이 흐르고 긴 것은 접는다.
fn old_compare(then: &str, c: &Value, v: &str) -> R<String> {
    let pieces = items(at(c, "pieces")?)?;
    if pieces.is_empty() {
        return Ok(r#"<section class="ocmp" aria-label="지금 글과 비교"><p class="m">지금 글과 같아요</p></section>"#.to_owned());
    }
    let (del, add) = pieces.iter().try_fold((0, 0), |(d, a), p| -> R<(i128, i128)> {
        Ok((d + num(at(p, "removed")?)? as i128, a + num(at(p, "added")?)? as i128))
    })?;
    Ok(format!(
        r#"<section class="ocmp" aria-label="지금 글과 비교"><p class="m">변경 {}곳 | {del}줄 삭제 | {add}줄 추가</p><div class="ccols" aria-hidden="true"><b>그때 글 | 버전 {v}</b><b>지금 글</b></div>{}</section>"#,
        pieces.len(),
        diff_rows(then, pieces, get(c, "marks")?, false)?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(src: &str) -> Value {
        json::loads(src).unwrap()
    }

    fn back(ctx: &str) -> Value {
        p(&format!(
            r#"{{"id": 9, "kind": "mention", "label": "언급됨", "props": {{}}, {ctx}
                 "item": {{"id": 7, "kind": "note", "title": "부른 노트", "status": "active", "aliases": []}}}}"#
        ))
    }

    /// 할 일 머리 줄의 담당과 결과(노션 할 일 표의 담당·결과 칸). 담당은 잡은 이, 없으면 맡긴 곳이다. 결과는 PR 과 결과 주소의 짧은 이름 링크다.
    #[test]
    fn task_head_shows_owner_and_result_links() {
        let work = p(
            r#"{"assignee": null, "props": {"for": "grok-build", "pr": "https://github.com/o/n/pull/7", "result": "https://preview.example.com/x", "evidence": "글"}}"#,
        );
        assert_eq!(task_owner(&work).unwrap(), "grok-build");
        assert_eq!(
            task_results(&work).unwrap(),
            r#" <span class="m">결과</span> <a href="https://github.com/o/n/pull/7" rel="noreferrer">PR #7</a> <a href="https://preview.example.com/x" rel="noreferrer">preview.example.com</a>"#
        );
        assert_eq!(task_owner(&p(r#"{"assignee": "claude-code", "props": {"for": "agy"}}"#)).unwrap(), "claude-code");
        let mine = p(r#"{"assignee": null, "props": {}}"#);
        assert_eq!((task_owner(&mine).unwrap(), task_results(&mine).unwrap()), (String::new(), String::new()));
        assert_eq!(task_results(&p(r#"{"props": null}"#)).unwrap(), "");
    }

    #[test]
    fn backlink_blocks_mark_the_call_and_escape() {
        let got = link_li(
            &back(r#""ctx": [{"text": "<b>&</b> 회의에서 [[회고#하나|이것]] 을 **정함**", "hits": [[14, 26]]}], "ctx_count": 1,"#),
            "&lt;-",
        )
        .unwrap();
        assert!(got.contains(r#"<span class="ctx">&lt;b&gt;&amp;&lt;/b&gt; 회의에서 <mark>이것</mark> 을 정함</span>"#), "{got}");
        assert!(!got.contains("ctxmore"), "{got}");
    }

    #[test]
    fn backlink_row_shows_the_calling_notes_day() {
        let got = link_li(&back(r#""day": "2026-12-04","#), "&lt;-").unwrap();
        assert_eq!(got, "<li>언급됨 &lt;- <a href=\"/item/7\">부른 노트</a> <span class=\"m\">메모 | 12/4</span></li>");
        let none = link_li(&back(r#""day": null,"#), "&lt;-").unwrap();
        assert!(none.contains(r#"<span class="m">메모</span>"#), "{none}");
    }

    #[test]
    fn links_stay_a_plain_list_up_to_ten_and_group_by_kind_beyond() {
        let row = |i: usize| {
            let (kind, label) = if i < 2 { ("mention", "본문 언급") } else { ("related", "관련") };
            p(&format!(
                r#"{{"id": {i}, "kind": "{kind}", "label": "{label}", "item": {{"id": {i}, "kind": "note", "title": "노트 {i}", "status": "active"}}}}"#
            ))
        };
        let rows: Vec<Value> = (0..13).map(row).collect();
        let linked = |n: usize| rows[..n].iter().enumerate().map(|(i, x)| (x, if i == 12 { "&lt;-" } else { "-&gt;" })).collect::<Vec<_>>();
        let plain = link_rows(&linked(10)).unwrap();
        assert!(plain.starts_with("<ul><li>본문 언급 -&gt; <a href=\"/item/0\">노트 0</a>") && !plain.contains("lgrp"), "{plain}");
        let got = link_rows(&linked(13)).unwrap();
        // 본문 언급 2(펴짐), 관련 10(펴짐), 들어오는 관련 1(펴짐). 줄에는 묶음 이름을 다시 적지 않는다
        for want in [
            r#"<details class="lgrp" id="lg-out-mention" open><summary>본문 언급 -&gt;<span class="m">2</span></summary><ul><li><a href="/item/0">노트 0</a>"#,
            r#"<details class="lgrp" id="lg-out-related" open><summary>관련 -&gt;<span class="m">10</span></summary>"#,
            r#"<details class="lgrp" id="lg-in-related" open><summary>관련 &lt;-<span class="m">1</span></summary><ul><li><a href="/item/12">노트 12</a>"#,
            r#"<input type="search" class="lfind""#,
        ] {
            assert!(got.contains(want), "{want}\n{got}");
        }
        // 한 묶음이 10줄을 넘으면 접어 둔다
        let more: Vec<Value> = (2..13).map(row).collect();
        let folded = link_rows(&more.iter().map(|x| (x, "-&gt;")).collect::<Vec<_>>()).unwrap();
        assert!(folded.contains(r#"id="lg-out-related"><summary>관련 -&gt;<span class="m">11</span>"#), "{folded}");
    }

    #[test]
    fn backlink_blocks_group_under_the_note_with_more_count() {
        let ctx = r#""ctx": [{"text": "- 위 [[대상]]\n  - 아래 **굵게**", "hits": [[4, 10]]}, {"text": "…가가 [[대상|별칭]] 나…", "hits": [[4, 13]]}], "ctx_count": 5,"#;
        let got = link_li(&back(ctx), "&lt;-").unwrap();
        assert_eq!(
            got,
            "<li>언급됨 &lt;- <a href=\"/item/7\">부른 노트</a> <span class=\"m\">메모</span>\
             <span class=\"ctx\">위 <mark>대상</mark>\n아래 굵게</span><span class=\"ctx\">…가가 <mark>별칭</mark> 나…</span>\
             <span class=\"ctxmore m\">외 3곳</span></li>"
        );
    }

    #[test]
    fn backlink_without_blocks_or_with_bad_hits_stays_plain() {
        for ctx in ["", r#""ctx": [],"#, r#""ctx": null, "ctx_count": 0,"#] {
            let got = link_li(&back(ctx), "&lt;-").unwrap();
            assert!(!got.contains("ctx"), "{got}");
        }
        // 글에 든 표식 글자는 지우고, 자리가 글 밖이면 표시 없이 글만
        let got =
            link_li(&back("\"ctx\": [{\"text\": \"앞\u{e000}[[대상]]\u{e001} 뒤\", \"hits\": [[1, 99]]}], \"ctx_count\": 1,"), "&lt;-")
                .unwrap();
        assert!(got.contains(r#"<span class="ctx">앞대상 뒤</span>"#), "{got}");
    }

    #[test]
    fn backlink_block_without_text_is_skipped() {
        let got =
            link_li(&back(r#""ctx": [{"text": null, "hits": []}, {"text": "가 [[대상]]", "hits": [[2, 8]]}], "ctx_count": 2,"#), "&lt;-")
                .unwrap();
        assert!(got.ends_with(r#"<span class="m">메모</span><span class="ctx">가 <mark>대상</mark></span></li>"#), "{got}");
    }

    #[test]
    fn peek_note_escapes() {
        assert_eq!(peek_note("<b>&"), r#"<p class="m">&lt;b&gt;&amp;</p>"#);
    }

    #[test]
    fn old_page_words_say_version() {
        let none = old_page("7", &p("[]"), None, None, &p(r#""user""#)).unwrap();
        assert!(none.contains("남은 버전이 없어요"), "{none}");
        let rows = p(r#"[{"version": 3, "at": "2026-12-01T09:00:00+09:00", "actor": "user", "chars": 3},
                         {"version": 1, "at": "2026-11-30T09:00:00+09:00", "actor": "user", "chars": 2}]"#);
        let shown = p(r#"{"version": 1, "current": 3, "at": "2026-11-30T09:00:00+09:00", "actor": "user", "body": "첫 글"}"#);
        let cmp =
            p(r#"{"pieces": [{"n": 1, "line": 1, "removed": 1, "added": 1, "before": "첫 글", "after": "둘째 글"}], "marks": [null]}"#);
        let got = old_page("7", &rows, Some(&shown), Some(&cmp), &p(r#""user""#)).unwrap();
        assert!(got.contains("<b>그때 글 | 버전 1</b>"), "{got}");
        assert!(!got.contains("판"), "{got}");
    }

    /// 노트 4-2: 같은 사람이 10분 안에 이어 쓴 버전은 가장 새 것만 줄로 두고 나머지를 접는다. 사람이 바뀌거나 10분을 넘으면 새 줄이다.
    #[test]
    fn old_page_folds_versions_written_within_ten_minutes() {
        let at = |v: u32, hm: &str, who: &str| {
            format!(r#"{{"version": {v}, "at": "2026-12-21T{hm}:00+09:00", "actor": "{who}", "chars": {v}}}"#)
        };
        let rows = p(&format!(
            "[{}]",
            [
                at(7, "10:31", "user"),
                at(6, "10:30", "user"),
                at(5, "10:21", "user"),
                at(4, "10:20", "user"),
                at(3, "10:19", "mybot"),
                at(2, "10:18", "user"),
                at(1, "09:00", "user")
            ]
            .join(",")
        ));
        let lis = |h: &str| h.matches("<li").count();
        let list = old_page("7", &rows, None, None, &p(r#""user""#)).unwrap();
        // 7·6·5 가 한 묶음(10:31 에서 10분 안), 4 는 10분을 넘어 새 줄, 3 은 다른 사람, 2 와 1 은 80분 떨어져 따로다
        assert_eq!(list.matches(r#"<li class="vmore">"#).count(), 1, "{list}");
        assert!(list.contains(r#"<li class="vmore"><details><summary>10분 안에 이어 쓴 버전 2개</summary><ul class="log vers"><li><a href="/item/7?old=6">"#), "{list}");
        assert_eq!(lis(&list), 8, "버전 일곱 줄은 다 있고 접는 줄이 하나 더 있다 {list}");
        let head = list.find(r#"old=7""#).unwrap();
        assert!(head < list.find("vmore").unwrap() && list.find("vmore").unwrap() < list.find(r#"old=4""#).unwrap(), "{list}");
        // 고른 버전이 접힌 쪽에 있으면 펴 둔다
        let shown = p(r#"{"version": 5, "current": 7, "at": "2026-12-21T10:21:00+09:00", "actor": "user", "body": "글"}"#);
        let got = old_page("7", &rows, Some(&shown), None, &p(r#""user""#)).unwrap();
        assert!(
            got.contains(r#"<li class="vmore"><details open>"#)
                && got.contains(r#"<li class="on"><a href="/item/7?old=5" aria-current="true">"#),
            "{got}"
        );
        // 시각을 못 읽는 줄은 묶지 않는다
        let odd =
            p(r#"[{"version": 2, "at": null, "actor": "user", "chars": 1}, {"version": 1, "at": null, "actor": "user", "chars": 1}]"#);
        assert!(!old_page("7", &odd, None, None, &p(r#""user""#)).unwrap().contains("vmore"));
    }

    /// 지어낸 영역 목록. 큰 영역 「일」(1) 아래 회의·보고·기획, 「집」(5) 아래 청소·장보기, 작은 영역 없는 운동·사진·여행.
    fn area_choices() -> Value {
        let rows = [
            (1, "일", None, 9),
            (2, "회의", Some(1), 3),
            (3, "보고", Some(1), 0),
            (4, "기획", Some(1), 6),
            (5, "집", None, 4),
            (6, "청소", Some(5), 1),
            (7, "장보기", Some(5), 3),
            (8, "운동", None, 7),
            (9, "사진", None, 0),
            (10, "여행 준비", None, 2),
        ];
        let list: Vec<String> = rows
            .iter()
            .map(|(id, name, up, n)| {
                let up = up.map_or("null".to_owned(), |u: i32| u.to_string());
                format!(r#"{{"id": {id}, "name": "{name}", "subkind": "area", "parent_id": {up}, "todo": {n}, "done": 0}}"#)
            })
            .collect();
        p(&format!("[{}]", list.join(",")))
    }

    fn area_task(title: &str, on: &str) -> Value {
        p(&format!(r#"{{"id": 42, "kind": "task", "title": "{title}", "areas": [{on}]}}"#))
    }

    fn pressed(html: &str) -> Vec<String> {
        html.split(r#"data-area=""#).skip(1).map(|x| x[..x.find('"').unwrap()].to_owned()).collect()
    }

    /// 영역이 많으면 줄에는 붙은 영역과 후보 넷만 서고, 나머지는 「영역 추가」가 펴는 칸에서 고른다(2027-01-01).
    #[test]
    fn area_box_shows_attached_and_hints_then_the_panel() {
        let meet = r#"{"id": 2, "name": "회의", "link_id": 70, "via": null, "parent": {"id": 1, "name": "일"}}"#;
        let got = area_box(&area_task("다음 주 보고서 초안", meet), &area_choices()).unwrap();
        let (row, panel) = got.split_at(got.find(r#"<div class="apanel""#).unwrap());
        // 붙은 「일 > 회의」 뒤에 후보 넷이 이름순으로 선다: 할 일 수가 많은 운동, 같은 큰 영역 아래 기획, 제목에 든 보고,
        // 장보기(큰 영역 일·집은 합친 수라 빠진다)
        assert_eq!(pressed(row), ["2", "8", "4", "3", "7"], "{row}");
        assert!(row.starts_with(r#"<div class="areas" data-id="42"><span class="m">영역</span> "#), "{row}");
        assert!(
            row.contains(r#"<button type="button" class="area" data-area="2" data-link="70" aria-pressed="true">일 &gt; 회의</button>"#),
            "{row}"
        );
        assert!(row.contains(r#"<button type="button" class="aadd" aria-expanded="false" aria-controls="ap-42">영역 추가"#), "{row}");
        assert_eq!(row.matches(r#"class="said""#).count(), 1);
        // 칸에는 열 영역이 다 있고, 작은 영역을 거느린 큰 영역만 접힌 묶음이다
        assert_eq!(pressed(panel).len(), 10, "{panel}");
        assert!(panel.starts_with(r#"<div class="apanel" id="ap-42" hidden>"#), "{panel}");
        assert!(panel.contains(r#"<details class="abig" id="ab-42-1"><summary>일</summary><ul class="asub"><li><button type="button" class="area" data-area="1" aria-pressed="false" aria-label="일">일<span class="m">큰 영역</span></button></li>"#), "{panel}");
        assert!(panel.contains(r#"data-area="2" data-link="70" aria-pressed="true" aria-label="일 &gt; 회의">회의</button>"#), "{panel}");
        assert!(panel.contains(r#"<details class="abig" id="ab-42-5">"#) && !panel.contains(r#"id="ab-42-8""#), "{panel}");
        assert!(
            panel.contains(
                r#"<li><button type="button" class="area" data-area="8" aria-pressed="false" aria-label="운동">운동</button></li>"#
            ),
            "{panel}"
        );
        assert!(panel.contains(r#"<p class="m anone" hidden>일치하는 영역이 없어요</p>"#));
    }

    /// 붙지 않은 영역이 후보 수보다 하나 많을 때까지는 전처럼 다 세우고 고르는 칸을 두지 않는다. 영역이 없으면 칸도 없다.
    #[test]
    fn area_box_keeps_every_chip_when_areas_are_few() {
        let few = p(r#"[{"id": 8, "name": "운동", "subkind": "area"}, {"id": 9, "name": "사진", "subkind": "area"},
            {"id": 11, "name": "글", "subkind": "area"}, {"id": 12, "name": "돈", "subkind": "area"},
            {"id": 13, "name": "몸", "subkind": "area"}, {"id": 14, "name": "책", "subkind": "project"}]"#);
        let got = area_box(&area_task("아무 일", ""), &few).unwrap();
        assert_eq!(pressed(&got).len(), 5, "{got}");
        assert!(!got.contains("aadd") && !got.contains("apanel"), "{got}");
        assert_eq!(area_box(&area_task("아무 일", ""), &p("[]")).unwrap(), "");
    }

    /// 후보는 근거가 있는 영역만이다. 붙은 것이 없고 제목도 안 맞으면 할 일 수가 많은 것부터, 수가 없는 영역은 세우지 않는다.
    #[test]
    fn area_hints_need_a_reason() {
        let rows = area_rows(&area_task("산책", ""), &area_choices()).unwrap();
        let ids = |v: Vec<&Value>| v.iter().map(|a| str_of(at(a, "id").unwrap())).collect::<Vec<_>>();
        assert_eq!(ids(area_hints(&area_task("산책", ""), &rows).unwrap()), ["8", "4", "2", "7"]);
        // 이름 통째나 첫 낱말이 제목에 들면 앞선다(여행 준비 = 「여행」)
        assert_eq!(ids(area_hints(&area_task("여름 여행 숙소", ""), &rows).unwrap()), ["10", "8", "4", "2"]);
        let none = p(r#"[{"id": 1, "name": "일", "subkind": "area"}, {"id": 2, "name": "집", "subkind": "area"}]"#);
        assert!(area_hints(&area_task("산책", ""), &area_rows(&area_task("산책", ""), &none).unwrap()).unwrap().is_empty());
    }

    #[test]
    fn title_has_reads_whole_name_or_first_word() {
        assert!(title_has("오늘 식단 사진", "식단 기록"));
        assert!(title_has("사람 만나기", "사람과 약속"));
        assert!(title_has("회의록 정리", "정리"), "이름 통째는 흔한 말이어도 맞는다");
        assert!(!title_has("보고서 초안", "소설 초안"), "뒤 낱말로는 맞추지 않는다");
        assert!(!title_has("회의 메모 정리", "정리 방법"), "첫 낱말이 흔한 말이면 맞추지 않는다");
        assert!(!title_has("집중 시간", "집"), "한 글자 이름으로는 맞추지 않는다");
    }
}
