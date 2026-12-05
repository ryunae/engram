//! 원고 「목록」 보기(`/write/<원고>?view=list`)와, 옮길 곳을 찾아 고르는 「옮기기」 창.
//! 둘 다 원고 나무 전체(`/ms/tree`)로 그린다. 그 읽기가 없는 API(064 전)에서는 목록 단추가 없고 옮기기 창은 예전 것이다(`write.rs`).
//! 거르기(칩, 찾기)와 여러 개 고르기, 묶음 옮기기, 진행 한 번에 바꾸기는 wlist.js 가 한다.
//! 본문 검색(`?q=…&body=1`)은 같은 표에 그 단어가 나온 글만 남기고 줄마다 단어 주변 글을 붙인다(`/ms/find`).
//! 「바꾸기」(`?find=…[&to=…][&case=1]`)는 글자 그대로 나온 글을 빠짐없이 보여 주고(`/ms/find-exact`), 바꿀 말이 있으면 바뀌기 전·후를 같이 보여 준다.
//! 바꾸기 자체는 wlist.js 가 동작 `ms-replace` 로 보낸다(고른 글만, 글마다 스냅샷이 먼저 남는다).

use std::collections::HashMap;

use super::write::{W, grouped, holds, role_word, shut, wl};
use super::*;
use crate::edits::MS_ROLES;

/// 본문 검색이 한 번에 받는 글 수(`screen::write_view` 의 `limit`). 이만큼 찼으면 「더 보기」로 `FIND_TOP` 까지 받는다.
const FIND_MAX: usize = 50;
const FIND_TOP: usize = 200;
/// 정확히 찾기가 처음에 보여 주는 줄 수. 나머지는 「더 보기」로 이만큼씩 편다(wlist.js).
const EXACT_ROWS: usize = 50;

/// 목록 보기에 주소로 온 찾기 값들. `exact` 는 `/ms/find-exact` 의 답(없으면 null)이고 `find`·`with`·`case` 는 그때의 말이다.
pub(super) struct Seek<'a> {
    pub(super) term: &'a str,
    pub(super) found: &'a Value,
    pub(super) more: bool,
    pub(super) exact: &'a Value,
    pub(super) find: &'a str,
    pub(super) with: &'a str,
    pub(super) case: bool,
}

/// 나무의 한 줄과 그 자리. `names`·`ids` 는 원고 아래부터 자기까지다.
struct Node<'a> {
    r: &'a Value,
    id: String,
    parent: String,
    names: Vec<String>,
    ids: String,
}

/// 휴지통의 글과 그 아래를 뺀 나무. 차례 순서 그대로다.
fn nodes<'a>(w: &W<'_>, tree: &'a Value) -> R<Vec<Node<'a>>> {
    // 그릇 id → (이름 길, id 길). 없는 그릇은 휴지통 아래라 건너뛴다
    let mut seen: HashMap<String, (Vec<String>, String)> = HashMap::from([(w.root.to_owned(), (Vec::new(), w.root.to_owned()))]);
    let mut out = Vec::new();
    for r in items(at(tree, "items")?)? {
        let (id, parent) = (id_of(r, "id")?, id_of(r, "parent")?);
        let Some((names, ids)) = seen.get(&parent) else { continue };
        if shut(r)? {
            continue;
        }
        let mut names = names.clone();
        names.push(str_of(at(r, "title")?));
        let ids = format!("{ids} {id}");
        seen.insert(id.clone(), (names.clone(), ids.clone()));
        out.push(Node { r, id, parent, names, ids });
    }
    Ok(out)
}

fn path_word(names: &[String], book: &str) -> String {
    if names.is_empty() { format!("{} (맨 위)", e(book)) } else { names.iter().map(|n| e(n)).collect::<Vec<_>>().join(" > ") }
}

/// 「11/24」. 고친 기록이 없으면 빈 글자다.
fn day_word(v: &Value) -> R<String> {
    Ok(match v {
        Value::Str(iso) => date::here_of(iso).map_or(String::new(), |t| format!("{}/{}", t.date.m, t.date.d)),
        _ => String::new(),
    })
}

/// 「4,812 / 5,000」(공백 포함 글자 / 목표). 목표가 없으면 글자 수만이다.
fn size_word(r: &Value) -> R<String> {
    let (sp, target) = (get(r, "chars_sp")?, get(r, "target_chars")?);
    if matches!(sp, Value::Null) {
        return Ok(String::new());
    }
    Ok(if truthy(target) { format!("{} / {}", grouped(sp)?, grouped(target)?) } else { grouped(sp)? })
}

/// 발행 여부. 회차만 가른다. 발행일(`published_at`)이 있으면 발행이다.
fn pub_word(r: &Value) -> R<&'static str> {
    Ok(if !is(get(r, "role")?, "episode") {
        ""
    } else if truthy(get(r, "published_at")?) {
        "y"
    } else {
        "n"
    })
}

/// 본문 검색으로 찾은 글 하나: 단어가 나온 횟수와 단어 주변 글.
struct Hit {
    n: i128,
    text: String,
}

/// 찾은 글 id → `Hit`. 뜻으로만 찾은 글은 횟수가 0 이다.
fn hits(found: &Value) -> R<HashMap<String, Hit>> {
    let mut out = HashMap::new();
    for r in items(at(found, "items")?)? {
        out.insert(id_of(r, "id")?, Hit { n: num(at(r, "hits")?)?, text: str_or(get(r, "text")?) });
    }
    Ok(out)
}

/// 단어 주변(앞 40자부터 160자)만 남기고 단어에 `<mark>` 를 친다. 단어는 빈칸으로 나눈 것 각각이고 대소문자를 가리지 않는다.
fn snippet(text: &str, term: &str) -> String {
    let low = |c: char| c.to_lowercase().next().unwrap_or(c);
    let cs: Vec<char> = text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
    let lows: Vec<char> = cs.iter().map(|c| low(*c)).collect();
    let words: Vec<Vec<char>> = term.split_whitespace().map(|w| w.chars().map(low).collect()).collect();
    let (mut spots, mut i) = (Vec::new(), 0);
    while i < lows.len() {
        match words.iter().filter(|w| lows[i..].starts_with(w)).map(Vec::len).max() {
            Some(n) if n > 0 => {
                spots.push((i, i + n));
                i += n;
            }
            _ => i += 1,
        }
    }
    let from = spots.first().map_or(0, |s: &(usize, usize)| s.0.saturating_sub(40));
    let to = (from + 160).min(cs.len());
    let word = |a: usize, b: usize| e(&cs[a..b].iter().collect::<String>());
    let (mut out, mut at) = (if from > 0 { "...".to_owned() } else { String::new() }, from);
    for (a, b) in spots {
        if a >= to {
            break;
        }
        let b = b.min(to);
        out += &format!("{}<mark>{}</mark>", word(at, a), word(a, b));
        at = b;
    }
    out + &word(at, to) + if to < cs.len() { "..." } else { "" }
}

/// 그 글에 연결된 시트 id 들(`cast`, `setting`). 빈칸으로 잇는다.
fn tied(r: &Value, k: &str) -> R<Vec<String>> {
    let v = get(r, k)?;
    if truthy(v) { items(v)?.iter().map(|x| Ok(str_of(x))).collect() } else { Ok(Vec::new()) }
}

/// 표의 한 줄. 거르기에 쓰는 값은 `data-…` 로 싣는다(wlist.js). 좁은 화면은 `.meta` 한 줄로 접는다(wlist.css).
/// 본문 검색으로 찾은 글이면 아래에 단어 주변 글과 나온 횟수가 붙는다.
fn row_li(w: &W<'_>, n: &Node<'_>, hit: Option<(&Hit, &str)>) -> R<String> {
    let r = n.r;
    let s = |k: &str| -> R<String> { Ok(str_or(get(r, k)?)) };
    let (title, state, label, pov, place) = (s_of(at(r, "title")?)?, s("scene_status")?, s("label")?, s("pov")?, s("place")?);
    let role = str_or(get(r, "role")?);
    let ep =
        if role == "episode" && truthy(get(r, "episode_no")?) { format!("{}화", int_of(get(r, "episode_no")?)?) } else { String::new() };
    let (size, day) = (size_word(r)?, day_word(get(r, "edited_at")?)?);
    let sp = if matches!(get(r, "chars_sp")?, Value::Null) { "0".to_owned() } else { int_of(get(r, "chars_sp")?)? };
    let find = [&ep, title, &s("synopsis")?, &pov, &place].map(|x| x.to_lowercase()).join(" ");
    let who = some_of(&[&pov, &place], " | ");
    let state_html =
        if state.is_empty() { r#"<span class="st"></span>"#.to_owned() } else { format!(r#"<span class="st on">{}</span>"#, e(&state)) };
    Ok(format!(
        r#"<li class="wlr" data-ms="{id}" data-version="{}" data-parent="{}" data-st="{}" data-role="{}" data-label="{}" data-pub="{}" data-n="{sp}" data-cast="{}" data-setting="{}" data-find="{}"{}{}><label class="wlc"><input type="checkbox" aria-label="'{}' 선택"></label><a class="t" href="/write/{}?at={id}">{}<span class="tt">{}</span>{}</a>{state_html}<span class="num sz">{}</span><span class="wpv">{}</span><span class="wpl">{}</span><span class="num dt">{}</span><span class="meta">{}</span>{}</li>"#,
        id_of(r, "version")?,
        e(&n.parent),
        e(&state),
        e(&role),
        e(&label),
        pub_word(r)?,
        tied(r, "cast")?.join(" "),
        tied(r, "setting")?.join(" "),
        e(&find),
        hit.map_or(String::new(), |(h, _)| format!(r#" data-hits="{}""#, h.n)),
        wl(w, &label)?,
        e(title),
        e(w.root),
        if ep.is_empty() { String::new() } else { format!(r#"<span class="ep">{ep}</span>"#) },
        e(title),
        if who.is_empty() { String::new() } else { format!("<small>{}</small>", e(&who)) },
        e(&size),
        e(&pov),
        e(&place),
        e(&day),
        e(&some_of(&[&size, &pov, &day], " | ")),
        hit.map_or(String::new(), |(h, term)| format!(
            r#"<p class="hit">{}{}</p>"#,
            snippet(&h.text, term),
            if h.n > 0 { format!(r#" <span class="num">{}곳</span>"#, h.n) } else { String::new() }
        )),
        id = n.id
    ))
}

/// 칩 하나. 누르면 켜지고 같은 묶음 안에서는 「또는」, 묶음 사이는 「그리고」로 거른다.
fn chip(f: &str, v: &str, word: &str, n: usize) -> String {
    format!(r#"<button type="button" class="chip" data-f="{f}" data-v="{}" aria-pressed="false">{}<i>{n}</i></button>"#, e(v), e(word))
}

fn chips(types: &Value, rows: &[&Node<'_>], names: &HashMap<String, String>) -> R<String> {
    let count = |k: &str, v: &str| -> R<usize> {
        let mut n = 0;
        for x in rows {
            n += usize::from(str_or(get(x.r, k)?) == v);
        }
        Ok(n)
    };
    let present = |k: &str| -> R<Vec<String>> {
        let mut out: Vec<String> = Vec::new();
        for x in rows {
            let v = str_or(get(x.r, k)?);
            if !v.is_empty() && !out.contains(&v) {
                out.push(v);
            }
        }
        Ok(out)
    };
    let group = |name: &str, chips: Vec<String>| {
        if chips.is_empty() { String::new() } else { format!(r#"<span class="sep">{name}</span>{}"#, chips.concat()) }
    };
    // 진행: 틀의 선택지 차례대로, 그 밖의 값과 「없음」은 있을 때만
    let mut states = super::write::choices(types, "scene_status")?;
    for v in present("scene_status")? {
        if !states.contains(&v) {
            states.push(v);
        }
    }
    let mut st = Vec::new();
    for v in &states {
        // 한 건도 없는 선택지는 내지 않는다
        let n = count("scene_status", v)?;
        if n > 0 {
            st.push(chip("st", v, v, n));
        }
    }
    let none = count("scene_status", "")?;
    if none > 0 && !st.is_empty() {
        st.push(chip("st", "", "없음", none));
    }
    // 종류: 두 가지 넘게 섞여 있을 때만
    let roles = present("role")?;
    let mut kinds = Vec::new();
    if roles.len() > 1 {
        for v in MS_ROLES {
            if roles.iter().any(|r| r == v) {
                kinds.push(chip("role", v, role_word(&Value::str(v)), count("role", v)?));
            }
        }
    }
    // 발행: 회차가 있을 때만. 발행일이 있으면 발행이다
    let (mut out_n, mut wait_n) = (0, 0);
    for x in rows {
        match pub_word(x.r)? {
            "y" => out_n += 1,
            "n" => wait_n += 1,
            _ => {}
        }
    }
    let published =
        if out_n + wait_n > 0 { vec![chip("pub", "y", "발행", out_n), chip("pub", "n", "미발행", wait_n)] } else { Vec::new() };
    let mut labels = Vec::new();
    for v in present("label")? {
        labels.push(chip("label", &v, &v, count("label", &v)?));
    }
    // 인물·장소: 시트가 연결된 글이 있을 때만. 누르면 그 시트가 연결된 글만 남는다. 이름을 모르는 시트(휴지통 등)는 뺀다
    let sheets = |k: &str| -> R<Vec<String>> {
        let mut seen: Vec<(String, usize)> = Vec::new();
        for x in rows {
            for id in tied(x.r, k)? {
                match seen.iter_mut().find(|s| s.0 == id) {
                    Some(s) => s.1 += 1,
                    None => seen.push((id, 1)),
                }
            }
        }
        Ok(seen.iter().filter_map(|(id, n)| names.get(id).map(|name| chip(k, id, name, *n))).collect())
    };
    let all = [
        group("진행", st),
        group("종류", kinds),
        group("발행", published),
        group("라벨", labels),
        group("인물", sheets("cast")?),
        group("장소", sheets("setting")?),
    ]
    .concat();
    Ok(if all.is_empty() { all } else { format!(r#"<div class="wlchips" role="group" aria-label="필터">{all}</div>"#) })
}

/// 정확히 찾기의 결과. 글마다 한 줄이고 앞의 세 곳을 앞뒤 글과 함께 보여 준다. 바꿀 말이 있으면 바뀌기 전(`del`)과 후(`ins`)가 나란히 나온다.
/// 바꿀 수 있는 글에는 체크 칸이 있다(처음에는 모두 켜져 있다). 4만 자를 넘는 글은 표시만 한다(API 도 건너뛴다).
/// `EXACT_ROWS` 줄을 넘는 줄은 접어 두고 「더 보기」로 편다. 접힌 줄은 바꾸지 않는다(wlist.js).
fn exact_view(w: &W<'_>, all: &[Node<'_>], book: &str, k: &Seek<'_>) -> R<String> {
    let paths: HashMap<&str, &[String]> = all.iter().map(|n| (n.id.as_str(), n.names.as_slice())).collect();
    let flat = |t: &str| e(&t.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect::<String>());
    let swap = !k.with.is_empty();
    let rows = items(at(k.exact, "items")?)?;
    let (mut lis, mut ready, mut spots) = (String::new(), 0usize, 0i128);
    for (i, r) in rows.iter().enumerate() {
        let (id, title, hits, big) = (id_of(r, "id")?, s_of(at(r, "title")?)?, num(at(r, "hits")?)?, truthy(get(r, "big")?));
        let shown = items(at(r, "spots")?)?;
        let mut lines = String::new();
        for s in shown {
            let (before, hit, after) = (s_of(at(s, "before")?)?, s_of(at(s, "hit")?)?, s_of(at(s, "after")?)?);
            lines += &format!(
                "<li>{}{}{}{}{}</li>",
                if before.chars().count() >= 20 { "..." } else { "" },
                flat(before),
                if swap { format!("<del>{}</del><ins>{}</ins>", flat(hit), flat(k.with)) } else { format!("<mark>{}</mark>", flat(hit)) },
                flat(after),
                if after.chars().count() >= 20 { "..." } else { "" }
            );
        }
        let rest = hits - shown.len() as i128;
        let names = paths.get(id.as_str()).copied().unwrap_or(&[]);
        let pick = if swap && !big {
            if i < EXACT_ROWS {
                ready += 1;
                spots += hits;
            }
            format!(r#"<label class="wlc"><input type="checkbox" checked aria-label="'{}' 바꾸기"></label>"#, e(title))
        } else {
            r#"<span class="wlc"></span>"#.to_owned()
        };
        lis += &format!(
            r#"<li class="wlrr" data-ms="{id}" data-version="{}" data-hits="{hits}"{}{}>{pick}<a class="t" href="/write/{}?at={id}"><span class="tt">{}</span><small>{}</small></a><span class="num">{hits}곳</span><ul class="wlrx">{lines}</ul>{}{}</li>"#,
            id_of(r, "version")?,
            if big { " data-big" } else { "" },
            if i < EXACT_ROWS { "" } else { " hidden" },
            e(w.root),
            e(title),
            path_word(&names[..names.len().saturating_sub(1)], book),
            if rest > 0 { format!(r#"<p class="m wlrest">외 {rest}곳</p>"#) } else { String::new() },
            if big && swap { r#"<p class="m wlrest">4만 자가 넘는 글이라 바꾸지 않아요</p>"# } else { "" }
        );
    }
    let head = format!(
        r#"<p class="m wlfound"><b>'{}'</b> 정확히 찾기 <span class="wlrn">글 {} | {}곳</span>{}{} <a class="wlback" href="{}">목록으로</a></p>"#,
        e(k.find),
        rows.len(),
        int_of(at(k.exact, "hits")?)?,
        if k.case { " | 대소문자 구분" } else { "" },
        if k.find.chars().count() == 1 { " | 한 글자라 다른 단어 안에서도 일치해요" } else { "" },
        super::write::href(w.root, w.at, "list")
    );
    if rows.is_empty() {
        return Ok(format!(r#"{head}<p class="m">일치하는 글이 없어요</p>"#));
    }
    let more = if rows.len() > EXACT_ROWS {
        format!(r#"<button type="button" class="wlrmore">더 보기 <span class="num">{}</span></button>"#, rows.len() - EXACT_ROWS)
    } else {
        String::new()
    };
    let go = if swap {
        format!(
            r#"<div class="wlrgo" role="region" aria-label="바꾸기"><button type="button" class="wlrdo pri" data-find="{}" data-with="{}"{}{}>선택한 글 {ready}개에서 {spots}곳 바꾸기</button>{SAID}</div>"#,
            e(k.find),
            e(k.with),
            if k.case { " data-case" } else { "" },
            if ready == 0 { " disabled" } else { "" }
        )
    } else {
        r#"<p class="m">바꿀 말을 넣고 다시 찾으면 바꿀 수 있어요.</p>"#.to_owned()
    };
    Ok(format!(r#"{head}<ul class="wlrs" data-key="{}">{lis}</ul>{more}{go}"#, e(&format!("{}\u{1}{}\u{1}{}", k.find, k.with, k.case))))
}

/// 가운데의 「목록」. 찾기 칸과 필터 칩은 한 묶음(`.wltop`)이고 넓은 화면에서는 한 줄에 놓인다(wlist.css).
/// 가운데의 「목록」. 원고의 모든 글이 차례 순서로 한 표에 나온다. 그릇(장, 아래에 글이 든 것)은 줄이 아니라 묶음 제목이다.
/// `term` 과 `found`(`/ms/find`)가 있으면 본문 검색이다. 찾은 글만 차례 순서로 남고(본문이 있는 그릇도 줄로 나온다) 칩은 그 글들만 센다.
/// `lib`(`/ms/library`, 없으면 null)은 자료집에 있는 시트의 이름을 읽는 데만 쓴다.
/// `k.exact` 가 있으면 정확히 찾기다. 표 대신 그 결과(`exact_view`)가 나오고 「바꾸기」 칸이 펼쳐져 있다.
pub(super) fn list(w: &W<'_>, tree: &Value, types: &Value, book: &str, lib: &Value, k: &Seek<'_>) -> R<String> {
    let all = nodes(w, tree)?;
    let (term, found) = (k.term, k.found);
    let exact = truthy(k.exact);
    let found_raw = found;
    let found = if truthy(found) && !term.is_empty() { Some(hits(found)?) } else { None };
    let mut rows = Vec::new();
    for n in &all {
        if match &found {
            Some(f) => f.contains_key(&n.id),
            None => !holds(n.r)?,
        } {
            rows.push(n);
        }
    }
    let mut names: HashMap<String, String> = all.iter().map(|n| (n.id.clone(), n.names.last().cloned().unwrap_or_default())).collect();
    if truthy(lib) {
        for group in items(at(lib, "libraries")?)?.iter().map(|b| at(b, "sheets")).chain([at(lib, "local")]) {
            for s in items(group?)? {
                names.insert(id_of(s, "id")?, str_of(at(s, "title")?));
            }
        }
    }
    let paths: HashMap<&str, &[String]> = all.iter().map(|n| (n.id.as_str(), n.names.as_slice())).collect();
    // 묶음: 그릇이 바뀔 때마다 제목 줄을 낸다. 수와 글자는 거를 때마다 wlist.js 가 다시 센다
    let (mut body, mut i) = (String::new(), 0);
    while i < rows.len() {
        let parent = rows[i].parent.as_str();
        let (mut lis, mut chars, mut n) = (String::new(), 0i128, 0);
        while i < rows.len() && rows[i].parent == parent {
            lis += &row_li(w, rows[i], found.as_ref().and_then(|f| f.get(&rows[i].id)).map(|h| (h, term)))?;
            let sp = get(rows[i].r, "chars_sp")?;
            chars += if matches!(sp, Value::Null) { 0 } else { num(sp)? };
            n += 1;
            i += 1;
        }
        body += &format!(
            r#"<li class="wlg" data-g="{}"><span class="gp">{}</span><span class="num gn">{n} | {}자</span></li>{lis}"#,
            e(parent),
            path_word(paths.get(parent).copied().unwrap_or(&[]), book),
            grouped(&Value::Int(chars.to_string()))?
        );
    }
    let states: String =
        super::write::choices(types, "scene_status")?.iter().map(|o| format!(r#"<option value="{}">{}</option>"#, e(o), e(o))).collect();
    // 본문 검색의 머리 줄. 글과 곳의 수는 칩으로 거를 때마다 wlist.js 가 다시 센다
    let back = super::write::href(w.root, w.at, "list");
    let head = match &found {
        None => String::new(),
        Some(f) => {
            let spots: i128 = rows.iter().filter_map(|n| f.get(&n.id)).map(|h| h.n).sum();
            // 50건이 찼으면 「더 보기」로 200건까지 받는다. 거기서도 찼으면 빠짐없이 찾는 길(정확히 찾기)을 알린다
            let got = items(at(found_raw, "items")?)?.len();
            let more = if k.more && got >= FIND_TOP {
                " | 200건까지만 보여요. 전부 보려면 '바꾸기'에서 정확히 찾아 주세요".to_owned()
            } else if !k.more && got >= FIND_MAX {
                let at = if w.at == w.root { String::new() } else { format!("at={}&amp;", e(w.at)) };
                format!(
                    r#" | <a class="wlmore" href="/write/{}?{at}view=list&amp;q={}&amp;body=1&amp;more=1">더 보기</a>"#,
                    e(w.root),
                    e(&crate::v::quote(term, ""))
                )
            } else {
                String::new()
            };
            format!(
                r#"<p class="m wlfound"><b>'{}'</b> 본문 검색 <span class="wlfn">글 {} | {spots}곳</span>{}{more} <a class="wlback" href="{back}">목록으로</a></p>"#,
                e(term),
                rows.len(),
                if is(get(found_raw, "search")?, "keyword_only") { " | 단어로만 검색했어요" } else { "" },
            )
        }
    };
    let (head, table) = if exact { (String::new(), exact_view(w, &all, book, k)?) } else { (head, String::new()) };
    let table = if exact {
        table
    } else if rows.is_empty() && found.is_some() {
        r#"<p class="m">일치하는 글이 없어요</p>"#.to_owned()
    } else if rows.is_empty() {
        r#"<p class="m">글이 아직 없어요. 카드 보기에서 추가해 주세요.</p>"#.to_owned()
    } else {
        format!(
            r#"<ul class="wl"><li class="wlh"><label class="wlc"><input type="checkbox" class="wlall" aria-label="보이는 글 전체 선택"></label><span>제목</span><span>진행</span><span class="sz">글자 / 목표</span><span class="wpv">시점</span><span class="wpl">장소</span><span class="dt">수정일</span></li>{body}</ul><p class="m wlnone" hidden>일치하는 글이 없어요</p>"#
        )
    };
    let at_field = if w.at == w.root { String::new() } else { format!(r#"<input type="hidden" name="at" value="{}">"#, e(w.at)) };
    // 「바꾸기」 칸. 찾기 줄 아래에 펼쳐진다. 「찾기」는 미리 보기까지만 하고(GET), 바꾸는 단추는 결과 아래에 따로 있다
    let rep = format!(
        r#"<form class="wlrep fields" method="get" action="/write/{}" aria-label="찾아 바꾸기"{}>{at_field}<input type="hidden" name="view" value="list"><input type="text" class="wlrq" name="find" maxlength="100" value="{}" placeholder="찾을 말" aria-label="찾을 말" autocomplete="off" required><input type="text" class="wlrw" name="to" maxlength="100" value="{}" placeholder="바꿀 말" aria-label="바꿀 말" autocomplete="off"><label class="wlrc"><input type="checkbox" name="case" value="1"{}>대소문자 구분</label><button type="submit">찾기</button><p class="m">본문에서 글자 그대로 찾아요. 제목과 줄거리는 바꾸지 않아요.</p></form>"#,
        e(w.root),
        if exact { "" } else { " hidden" },
        e(k.find),
        e(k.with),
        if k.case { " checked" } else { "" }
    );
    Ok(format!(
        r#"<section class="wlist" aria-label="목록"{}><h1>{} <span class="m">글 {}</span></h1><div class="wltop"><form class="wlbar fields" method="get" action="/write/{}" role="search">{at_field}<input type="hidden" name="view" value="list"><input type="search" class="wlq" name="q" maxlength="100" value="{}" placeholder="제목, 줄거리, 시점, 장소에서 찾기" aria-label="제목, 줄거리, 시점, 장소에서 찾기"><input type="hidden" name="body" value="1"><button type="submit" class="wlgo">본문 검색</button><button type="button" class="wlrt" aria-expanded="{}">바꾸기</button></form>{}</div>{rep}{head}{table}<div class="wlsel fields" role="region" aria-label="선택한 글" hidden><b class="wln"></b><button type="button" class="wlmv pri">옮기기</button><select class="wlset" aria-label="진행 바꾸기"><option value="">진행 바꾸기</option>{states}<option value="-">없음으로</option></select><button type="button" class="wlx">선택 해제</button>{SAID}</div></section>"#,
        if found.is_some() { " data-body" } else { "" },
        e(book),
        all.iter().filter(|n| holds(n.r).is_ok_and(|h| !h)).count(),
        e(w.root),
        e(term),
        exact,
        if exact { String::new() } else { chips(types, &rows, &names)? }
    ))
}

/// 옮길 곳을 찾아 고르는 창. 펼쳤는지와 상관없이 원고의 모든 장이 나온다. 화면에 하나만 두고 카드의 옮기기 단추, 본문의 「옮기기」, 목록의 묶음 옮기기가 같이 쓴다.
/// `data-path` 는 원고부터 그 그릇까지의 id 라 옮길 글 자신과 그 아래를 막고, `data-kids` 는 그 그릇에 든 글의 차례라 「맨 앞에」와 「되돌리기」가 쓴다(wlist.js).
pub(super) fn move_box(w: &W<'_>, tree: &Value, book: &str) -> R<String> {
    let all = nodes(w, tree)?;
    let mut kids: HashMap<&str, Vec<&str>> = HashMap::new();
    for n in &all {
        kids.entry(n.parent.as_str()).or_default().push(n.id.as_str());
    }
    let opt = |id: &str, ids: &str, name: &str, path: &str| {
        let inside = kids.get(id).map_or(&[][..], Vec::as_slice);
        format!(
            r#"<button type="button" class="opt" role="option" aria-selected="false" data-dest="{id}" data-path="{ids}" data-kids="{}" data-name="{}"><span class="on">{path}</span><span class="num">{}</span></button>"#,
            inside.join(" "),
            e(name),
            if inside.is_empty() { String::new() } else { inside.len().to_string() }
        )
    };
    let mut opts = opt(w.root, w.root, "", &path_word(&[], book));
    for n in &all {
        if holds(n.r)? {
            opts += &opt(&n.id, &n.ids, n.names.last().map_or("", String::as_str), &path_word(&n.names, book));
        }
    }
    Ok(format!(
        r#"<dialog class="wmove fields wfind" aria-labelledby="wmove-t"><form><h2 id="wmove-t">옮기기</h2><input type="search" name="q" maxlength="100" placeholder="옮길 곳 찾기" aria-label="옮길 곳 찾기"><div class="wdest" role="listbox" aria-label="옮길 곳"><p class="lab wrecent-l" hidden>최근에 옮긴 곳</p><div class="wrecent"></div><p class="lab wall-l">모든 장</p><div class="wall">{opts}</div><p class="m wnone" hidden>일치하는 곳이 없어요</p></div><div class="wend" role="group" aria-label="위치"><button type="button" data-end="last" aria-pressed="true">맨 뒤에</button><button type="button" data-end="first" aria-pressed="false">맨 앞에</button></div>{SAID}<span class="row"><button type="button" class="wmove-x">취소</button><button type="submit" class="pri">여기로 옮기기</button></span></form></dialog>"#
    ))
}
