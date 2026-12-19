//! 원고 화면(/write). 왼쪽 차례, 가운데 본문 또는 카드 또는 제안·스냅샷 비교, 오른쪽 패널(정보·자료·AI·스냅샷 가운데 하나를 고른다).
//! 스냅샷 칸만은 서랍이 아니다. 1200px 이상에서만 오른쪽 패널이고 그 아래는 본문 아래 단추 줄 밑으로 펼친다(write.css).
//! 좁은 화면(767px 이하)은 가운데가 먼저이고 차례와 AI·자료 칸은 단추로 여는 서랍이다(write.css, write.js).
//! 자료집(틀 「자료집」)도 이 화면으로 연다. 시트를 고치고 더하고 차례를 바꾸는 곳이다.

use super::*;
use crate::edits::{LOG_MAX, MS_ROLES, MS_SHELF, MS_TYPE, NOTE_MAX, SUMMARY_MAX};
use crate::pages::diff::{marks_at, piece_row, side};

const ROLE_WORDS: [&str; 7] = ["장면", "장", "인물", "장소", "회차", "아이템", "설정"];
/// 시트의 역할. 자료 서랍이 이 차례로 묶는다. `(역할, 이름, 글에서 시트로 거는 연결)`.
const SHEET_ROLES: [(&str, &str, &str); 4] =
    [("character", "인물", "cast"), ("item", "아이템", "bookmark"), ("place", "장소", "setting"), ("lore", "설정", "bookmark")];
/// AI 칸의 일. `(값, 이름, 제안이 바꾸는 칸, 봇에게 시키는 말)`.
const AI_JOBS: [(&str, &str, &str, &str); 4] = [
    ("continue", "이어 쓰기", "body", "지금 본문 뒤를 이어 써 줘. 제안에는 본문 전체(지금 글 + 이어 쓴 글)를 넣어."),
    ("polish", "다듬기", "body", "문장을 다듬어 줘. 내용과 순서는 바꾸지 말고, 제안에는 본문 전체를 넣어."),
    ("synopsis", "장면 요약", "synopsis", "이 장면의 줄거리를 두세 문장으로 써 줘."),
    (
        "check",
        "일관성 검사",
        "flag",
        "인물, 장소 시트나 앞뒤 글과 어긋나는 문장을 찾아 줘. 본문은 고치지 말고 지적으로만 올려.\n지적 파일은 [{\"kind\": \"setting|time|voice|thread\", \"quote\": \"본문 문장을 글자 그대로\", \"against\": 어긋난 시트 id, \"note\": \"까닭\"}] 모양이야.",
    ),
];
/// 지적의 종류(073). `(값, 이름)`.
const FINDING_KINDS: [(&str, &str); 4] = [("setting", "설정 충돌"), ("time", "시간 어긋남"), ("voice", "말투"), ("thread", "미회수 복선")];

pub(super) struct W<'a> {
    pub(super) root: &'a str,
    pub(super) at: &'a str,
    levels: &'a Value,
    /// 틀의 라벨 칸 `colors`(라벨 이름 → `#rrggbb`). 없으면 `Null`.
    colors: &'a Value,
    /// 그릇 id → `/ms/words`(자기와 아래 글의 합계). 읽지 않은 그릇은 없다.
    totals: &'a Value,
    /// 연 것이 원고가 아니라 자료집이다.
    shelf: bool,
}

/// 라벨 색(`data-wl`, write.js 가 `--wl` 로 칠한다). 틀의 라벨 칸 `colors` 에 `#rrggbb` 로 있을 때만 준다.
/// 기본 색 이름 여섯(빨강 …)은 write.css 가 이름으로 칠한다. 라벨은 색 표시이고 시점은 따로 `pov` 칸이다.
pub(super) fn wl(w: &W<'_>, label: &str) -> R<String> {
    let c = match w.colors {
        Value::Dict(_) if !label.is_empty() => get(w.colors, label)?,
        _ => &Value::Null,
    };
    Ok(match c {
        Value::Str(c) if c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()) => {
            format!(r#" data-wl="{c}""#)
        }
        _ => String::new(),
    })
}

pub(super) fn href(root: &str, id: &str, view: &str) -> String {
    let at = if id == root { String::new() } else { format!("at={id}") };
    let view = if view.is_empty() { String::new() } else { format!("view={view}") };
    let query = some_of(&[&at, &view], "&");
    // 속성에 바로 넣는 글이라 & 는 미리 바꿔 둔다
    if query.is_empty() { format!("/write/{root}") } else { format!("/write/{root}?{}", query.replace('&', "&amp;")) }
}

/// 읽어 둔 층에서 그 글의 줄(`/ms/children` 의 한 줄).
fn row_of<'a>(w: &W<'a>, id: &str) -> R<Option<&'a Value>> {
    let Value::Dict(levels) = w.levels else { return Ok(None) };
    for level in levels.values() {
        for r in items(at(level, "items")?)? {
            if id_of(r, "id")? == id {
                return Ok(Some(r));
            }
        }
    }
    Ok(None)
}

/// 종류의 이름. 옛 폴더(`folder`)는 장으로 읽는다.
pub(super) fn role_word(role: &Value) -> &'static str {
    if is(role, "folder") {
        return "장";
    }
    MS_ROLES.iter().position(|r| is(role, r)).map_or("", |i| ROLE_WORDS[i])
}

/// `12345` → `12,345`.
pub(super) fn grouped(v: &Value) -> R<String> {
    let n = int_of(v)?;
    let (sign, digits) = n.strip_prefix('-').map_or(("", n.as_str()), |d| ("-", d));
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    Ok(format!("{sign}{out}"))
}

/// 회차 번호 「N화」. 회차가 아니거나 번호를 아직 안 적었으면 빈 글자다. `v` 는 `/ms/children` 의 줄이나 글의 props 다.
fn ep_word(v: &Value) -> R<String> {
    let no = get(v, "episode_no")?;
    Ok(if is(get(v, "role")?, "episode") && truthy(no) { format!("{}화", int_of(no)?) } else { String::new() })
}

/// 회차의 「4,812자 / 5,000자」(공백 포함). 회차가 아니거나 062 전의 API 라 글자 수가 없으면 빈 글자다.
fn ep_tally(r: &Value) -> R<String> {
    let (sp, target) = (get(r, "chars_sp")?, get(r, "target_chars")?);
    if !is(get(r, "role")?, "episode") || matches!(sp, Value::Null) {
        return Ok(String::new());
    }
    Ok(if truthy(target) { format!("{}자 / {}자", grouped(sp)?, grouped(target)?) } else { format!("{}자", grouped(sp)?) })
}

/// 다른 글을 담는 것. 장(옛 폴더도 장이다), 그리고 아래에 글이 이미 든 것이다. 카드를 그 위에 끌어 놓거나 「옮기기」로 그 안에 넣는다.
pub(super) fn holds(r: &Value) -> R<bool> {
    let role = get(r, "role")?;
    Ok(is(role, "chapter") || is(role, "folder") || num(at(r, "kids")?)? > 0)
}

/// 그릇의 합계 「합계 5,678자 · 낱말 1,234」(자기와 아래 글, 공백 포함). 합계를 읽지 않았으면 `None`, 옛 API(062 전)는 낱말만이다.
fn total<'a>(w: &W<'a>, id: &str) -> Option<&'a Value> {
    match w.totals {
        Value::Dict(m) => m.get(id),
        _ => None,
    }
}

fn sum_word(w: &W<'_>, id: &str) -> R<Option<String>> {
    let Some(t) = total(w, id) else { return Ok(None) };
    let (sp, words) = (get(t, "total_chars_sp")?, grouped(at(t, "total_words")?)?);
    Ok(Some(if matches!(sp, Value::Null) {
        format!("합계 단어 {words}")
    } else {
        format!("합계 {}자 | 단어 {words}", grouped(sp)?)
    }))
}

/// 원고의 오늘 쓴 양(`/ms/daily`). 하루 목표가 있으면 「오늘 1,240 / 3,000자」, 없으면 「오늘 1,240자」다.
pub(super) fn day_word(daily: &Value) -> R<String> {
    let (today, target) = (grouped(at(daily, "today")?)?, get(daily, "target")?);
    Ok(if truthy(target) { format!("오늘 {today} / {}자", grouped(target)?) } else { format!("오늘 {today}자") })
}

/// 더한 글자는 `+` 를 붙인다.
fn signed(n: i128) -> R<String> {
    Ok(format!("{}{}", if n > 0 { "+" } else { "" }, grouped(&Value::int(n))?))
}

/// 글자 수 줄의 「오늘 +1,240자」. 이 글이 오늘 달라진 만큼이고, 하루 목표가 있으면 원고의 오늘 합계와 목표가 붙는다.
/// 쓰는 동안에는 write.js 가 고쳐 센다: `data-off` 는 이 글의 (오늘 쓴 양 − 지금 글자 수), `data-rest` 는 다른 글이 오늘 쓴 양이다.
/// 시트와 제외한 글, 휴지통의 글은 세지 않아 이 말이 없다.
fn today_word(daily: &Value, it: &Value, sp: &Value) -> R<String> {
    let props = get(it, "props")?;
    let p = |k: &str| -> R<String> { Ok(if matches!(props, Value::Dict(_)) { str_or(get(props, k)?) } else { String::new() }) };
    if !truthy(daily)
        || matches!(sp, Value::Null)
        || SHEET_ROLES.iter().any(|r| p("role").is_ok_and(|v| v == r.0))
        || p("include")? == "제외"
        || shut(it)?
    {
        return Ok(String::new());
    }
    let mine = match cli::get_key(at(daily, "notes")?, &id_of(it, "id")?)? {
        Some(n) => num(n)?,
        None => 0,
    };
    let (today, target) = (num(at(daily, "today")?)?, get(daily, "target")?);
    let all = if truthy(target) {
        format!(
            r#" | 하루 목표 <span class="wdall" data-rest="{}">{}</span> / {}자"#,
            today - mine,
            grouped(at(daily, "today")?)?,
            grouped(target)?
        )
    } else {
        String::new()
    };
    Ok(format!(r#"오늘 <span class="wday" data-off="{}">{}</span>자{all}"#, mine - num(sp)?, signed(mine)?))
}

pub(super) fn shut(r: &Value) -> R<bool> {
    Ok(is(at(r, "status")?, "cancelled"))
}

/// 차례의 한 층. 읽어 둔 층만 편다. 안 편 그릇은 든 개수만 보인다.
fn tree(w: &W<'_>, parent: &str, depth: usize) -> R<String> {
    let Some(level) = cli::get_key(w.levels, parent)? else { return Ok(String::new()) };
    let mut out = String::new();
    for r in items(at(level, "items")?)? {
        if shut(r)? {
            continue;
        }
        let id = id_of(r, "id")?;
        let inner = if depth < 8 { tree(w, &id, depth + 1)? } else { String::new() };
        let kids = num(at(r, "kids")?)?;
        let count = if kids > 0 && inner.is_empty() { format!(r#"<span class="badge">{kids}</span>"#) } else { String::new() };
        let label = str_or(at(r, "label")?);
        // 회차는 「N화」가 제목 앞에, 공백 포함 글자 수가 뒤에 붙는다. data-ep 는 새 회차의 다음 번호를 정할 때 쓴다(write.js)
        let (ep, sp) = (ep_word(r)?, get(r, "chars_sp")?);
        let ep = if ep.is_empty() { ep } else { format!(r#"<span class="ep" data-ep="{}">{ep}</span>"#, int_of(get(r, "episode_no")?)?) };
        // 그릇은 아래 글까지 더한 글자 수다(없으면 낱말 수)
        let sum = match total(w, &id) {
            Some(t) if truthy(get(t, "total_chars_sp")?) => get(t, "total_chars_sp")?,
            Some(t) => at(t, "total_words")?,
            None => &Value::Null,
        };
        let size = if truthy(sum) {
            format!(r#"<span class="wn" title="하위 글 포함">{}</span>"#, grouped(sum)?)
        } else if is(get(r, "role")?, "episode") && truthy(sp) {
            format!(r#"<span class="wn">{}</span>"#, grouped(sp)?)
        } else {
            String::new()
        };
        out += &format!(
            r#"<li><a href="{}"{} data-label="{}"{}>{ep}<span class="t">{}</span>{size}{count}</a>{inner}</li>"#,
            href(w.root, &id, ""),
            if id == w.at { r#" class="on" aria-current="page""# } else { "" },
            e(&label),
            wl(w, &label)?,
            es(r, "title")?
        );
    }
    Ok(if out.is_empty() { out } else { format!("<ul>{out}</ul>") })
}

/// 왼쪽 차례. 맨 위 그릇(초고, 자료 …)마다 한 구역이고 구역 사이는 가는 선이다. 취소한 글은 접어 둔 휴지통에 모으고, 맨 아래 「더보기」 안에 「파일로 받기」와 「원고 삭제」가 있다.
fn binder(w: &W<'_>, title: &str, all: &Value, goal: &str) -> R<String> {
    let ix = icon("x");
    // 원고를 통째로 지우는 길은 차례 맨 아래 「더보기」 안에 둔다. 지울 수를 먼저 보이고 제목을 똑같이 입력해야 지운다(edit.js 의 wipe, 동작 `ms-purge`). 자료집에는 없다
    let wipe = if w.shelf {
        String::new()
    } else {
        // 파일로 받기(`/write/<원고>/export`, compile.rs). 원고 전체와, 글을 골랐으면 그 글과 그 아래만. 누르면 바로 내려받는다
        let links = |at: &str| {
            [("txt", "txt"), ("docx", "워드"), ("hwpx", "한글"), ("pdf", "PDF"), ("epub", "EPUB")]
                .iter()
                .map(|(f, word)| format!(r#"<a href="/write/{}/export?format={f}{at}" download>{word}</a>"#, e(w.root)))
                .collect::<String>()
        };
        let one = if w.at == w.root {
            String::new()
        } else {
            format!("<p><span>이 글만</span>{}</p>", links(&format!("&amp;at={}", e(w.at))))
        };
        let get = format!(r#"<div class="wget"><h3>파일로 받기</h3><p><span>원고 전체</span>{}</p>{one}</div>"#, links(""));
        format!(
            r#"<details class="wmore"><summary>더보기</summary>{goal}{get}<div class="wdel"><div class="wipe" data-id="{}" data-kind="project" data-title="{}" data-back="/write"><button type="button" class="bad" data-wipe="ms-purge">원고 삭제</button><div class="ask" hidden></div>{SAID}</div></div></details>"#,
            e(w.root),
            e(title)
        )
    };
    let mut out = format!(
        r#"<div class="whead"><a href="{}"{}>{}</a><button type="button" class="wclose" data-wopen="" aria-label="닫기">{ix}</button></div>"#,
        href(w.root, w.root, ""),
        if w.at == w.root { r#" class="on" aria-current="page""# } else { "" },
        e(title)
    );
    // 자료집은 맨 위가 그릇이 아니라 시트라서 한 구역에 줄로 세운다
    if w.shelf {
        out += &format!("<section>{}</section>", tree(w, w.root, 1)?);
    }
    for r in items(at(at(w.levels, w.root)?, "items")?)? {
        if shut(r)? || w.shelf {
            continue;
        }
        let id = id_of(r, "id")?;
        out += &format!(
            r#"<section><h2><a href="{}"{}>{}</a></h2>{}</section>"#,
            href(w.root, &id, ""),
            if id == w.at { r#" class="on" aria-current="page""# } else { "" },
            es(r, "title")?,
            tree(w, &id, 1)?
        );
    }
    // 휴지통은 나무 전체(`/ms/tree`)를 읽었으면 거기서, 아니면 읽어 둔 층에서 모은다(읽지 않은 층의 글은 빠진다)
    let (mut gone, mut gone_n) = (String::new(), 0);
    let mut put = |r: &Value| -> R<()> {
        if shut(r)? {
            let id = id_of(r, "id")?;
            gone_n += 1;
            gone += &format!(
                r#"<li><a href="{}"{}><span class="t">{}</span></a></li>"#,
                href(w.root, &id, "text"),
                if id == w.at { r#" class="on" aria-current="page""# } else { "" },
                es(r, "title")?
            );
        }
        Ok(())
    };
    if truthy(all) {
        for r in items(at(all, "items")?)? {
            put(r)?;
        }
    } else if let Value::Dict(levels) = w.levels {
        for level in levels.values() {
            for r in items(at(level, "items")?)? {
                put(r)?;
            }
        }
    }
    // 「휴지통 비우기」는 휴지통의 글과 그 아래 글을 모두 지운다. 지울 수를 먼저 보이고 그 수를 입력해야 지운다(edit.js 의 wipe, 동작 `ms-empty`)
    let gone = if gone.is_empty() {
        r#"<p class="m">비어 있어요</p>"#.to_owned()
    } else {
        format!(
            r#"<ul>{gone}</ul><div class="wipe" data-id="{}" data-kind="project" data-back="{}"><button type="button" class="bad" data-wipe="ms-empty">휴지통 비우기</button><div class="ask" hidden></div>{SAID}</div>"#,
            e(w.root),
            href(w.root, w.root, "")
        )
    };
    // 휴지통은 맨 아래 한 줄로 접어 둔다. 지금 연 글이 휴지통의 글이면 펴 둔다
    let open = if gone.contains(r#" class="on""#) { " open" } else { "" };
    Ok(format!(
        r#"<aside class="wbind" aria-label="차례">{out}<details class="trash"{open}><summary>휴지통 <span class="m">{gone_n}</span></summary>{gone}</details>{wipe}</aside>"#
    ))
}

/// 카드 한 장. 누르면 그 글로 간다. 손잡이(⠿)나 카드를 끌면 차례가 바뀐다(write.js).
/// `n` 은 판에 보이는 카드 가운데 몇째인지다. 저장된 차례(`pos`)는 휴지통에 든 글도 세어 쓰지 않는다.
fn card_li(w: &W<'_>, r: &Value, n: usize) -> R<String> {
    let id = id_of(r, "id")?;
    let state = str_or(at(r, "scene_status")?);
    let state = if state.is_empty() { String::new() } else { format!(r#"<span class="badge">{}</span>"#, e(&state)) };
    let synopsis = str_or(at(r, "synopsis")?);
    let synopsis = if synopsis.is_empty() { String::new() } else { format!(r#"<span class="syn">{}</span>"#, e(&synopsis)) };
    let (kids, target, label) = (num(at(r, "kids")?)?, str_or(at(r, "target")?), str_or(at(r, "label")?));
    // 회차는 공백 포함 글자 수와 목표가 먼저다. 옛 API(062 전)의 줄에는 글자 수가 없어 낱말만 보인다
    let (ep, sized) = (ep_word(r)?, ep_tally(r)?);
    let mut foot = match sum_word(w, &id)? {
        Some(sum) => vec![sum],
        None if sized.is_empty() => vec![format!("단어 {}", int_of(at(r, "words")?)?)],
        None => vec![sized],
    };
    if !target.is_empty() {
        foot.push(format!("목표 {}", e(&target)));
    }
    if kids > 0 {
        foot.push(format!("하위 {kids}개"));
    }
    let grip = icon("grip-vertical");
    // 목표 글자 수가 있는 회차는 카드 아래 가장자리에 채운 만큼 막대가 그려진다(write.css 의 `data-g`, 열 칸으로 나눈 값)
    let (sp, goal) = (get(r, "chars_sp")?, get(r, "target_chars")?);
    let bar = if is(get(r, "role")?, "episode") && !matches!(sp, Value::Null) && truthy(goal) && num(goal)? > 0 {
        format!(r#" data-g="{}""#, (num(sp)? * 10 / num(goal)?).clamp(0, 10))
    } else {
        String::new()
    };
    Ok(format!(
        r#"<li class="wcard" data-ms="{id}" data-label="{}"{}{}{bar}><a href="{}"><span class="top"><span class="n">{}</span>{}{state}</span><b>{}</b>{synopsis}<span class="m">{}</span></a><button type="button" class="grip" aria-label="순서 바꾸기" title="끌어서 순서 바꾸기">{grip}</button>{}</li>"#,
        e(&label),
        if holds(r)? { " data-holds" } else { "" },
        wl(w, &label)?,
        href(w.root, &id, ""),
        n,
        if ep.is_empty() {
            e(role_word(at(r, "role")?))
        } else {
            format!(r#"<span class="ep" data-ep="{}">{ep}</span>"#, int_of(get(r, "episode_no")?)?)
        },
        es(r, "title")?,
        foot.join(" | "),
        move_button(&id, w.at, &icon("folder-input"))
    ))
}

/// 「옮기기」 단추. 누르면 옮길 곳을 고르는 창(`move_box`)이 뜬다. 끌기가 어려운 폰과 아이패드, 키보드의 길이다.
fn move_button(id: &str, parent: &str, word: &str) -> String {
    format!(
        r#"<button type="button" class="wmv" data-ms="{id}" data-parent="{parent}" aria-haspopup="dialog" aria-label="다른 곳으로 옮기기" title="다른 장으로 옮기기">{word}</button>"#
    )
}

/// 옮길 곳 한 층. 읽어 둔 층의 그릇만 든다. `data-path` 는 원고부터 그 그릇까지의 id 라, 옮길 글 자신과 그 아래를 write.js 가 막는다.
fn move_options(w: &W<'_>, parent: &str, path: &str, depth: usize) -> R<String> {
    let Some(level) = cli::get_key(w.levels, parent)? else { return Ok(String::new()) };
    let mut out = String::new();
    for r in items(at(level, "items")?)? {
        if shut(r)? || !holds(r)? {
            continue;
        }
        let id = id_of(r, "id")?;
        let path = format!("{path} {id}");
        out += &format!(r#"<option value="{id}" data-path="{path}">{}{}</option>"#, "\u{3000}".repeat(depth), es(r, "title")?);
        if depth < 8 {
            out += &move_options(w, &id, &path, depth + 1)?;
        }
    }
    Ok(out)
}

/// 옮길 곳을 고르는 창. 화면에 하나만 두고 「옮기기」 단추마다 같이 쓴다. 맨 뒤에 넣는다(차례는 카드를 끌어 바꾼다).
fn move_box(w: &W<'_>, book: &str) -> R<String> {
    Ok(format!(
        r#"<dialog class="wmove fields" aria-labelledby="wmove-t"><form><h2 id="wmove-t">옮기기</h2><label>옮길 곳<select name="parent"><option value="{root}" data-path="{root}">{} (맨 위)</option>{}</select></label>{SAID}<span class="row"><button type="button" class="wmove-x">취소</button><button type="submit" class="pri">여기로 옮기기</button></span></form></dialog>"#,
        e(book),
        move_options(w, w.root, w.root, 1)?,
        root = w.root
    ))
}

/// 원고 맨 위의 장은 카드 한 장이 아니라 띠다: 제목 줄 아래에 그 장의 글이 카드로 놓이고 끝에 그 장의 새 글 칸이 있다.
/// 띠는 맨 위 판의 `.wcard` 라 끌어 차례를 바꾼다. 안의 카드는 그 장 안에서도, 다른 띠나 맨 위로도 끈다(write.js).
/// 맨 위가 아니거나, 그릇이 아니거나, 아래 층을 읽지 않았으면 `None`(카드로 그린다). 빈 장도 띠다(새 글 칸만 있다).
fn band(w: &W<'_>, r: &Value) -> R<Option<String>> {
    if w.shelf || w.at != w.root || !holds(r)? {
        return Ok(None);
    }
    let id = id_of(r, "id")?;
    let Some(level) = cli::get_key(w.levels, &id)? else { return Ok(None) };
    let inner = W { root: w.root, at: &id, levels: w.levels, colors: w.colors, totals: w.totals, shelf: w.shelf };
    let (mut lis, mut n, mut serial) = (String::new(), 0, false);
    for c in items(at(level, "items")?)? {
        if !shut(c)? {
            n += 1;
            lis += &card_li(&inner, c, n)?;
            serial |= is(get(c, "role")?, "episode");
        }
    }
    lis += &new_li(&inner, serial);
    let label = str_or(at(r, "label")?);
    let sum = sum_word(w, &id)?.map_or_else(String::new, |s| format!(" | {s}"));
    Ok(Some(format!(
        r#"<li class="wcard wband" data-ms="{id}" data-label="{}" data-holds{}><div class="bh"><a href="{}"><b>{}</b></a><span class="m">{n}개{sum}</span><button type="button" class="grip" aria-label="순서 바꾸기" title="끌어서 순서 바꾸기">{}</button>{}</div><ul class="wcards" data-parent="{id}">{lis}</ul></li>"#,
        e(&label),
        wl(w, &label)?,
        href(w.root, &id, ""),
        es(r, "title")?,
        icon("grip-vertical"),
        move_button(&id, w.at, &icon("folder-input"))
    )))
}

/// 새 글 칸. 원고 바로 아래에서는 장을, 장 안에서는 장면을 미리 고른다.
/// 종류와 추가 단추는 늘 보여 제목보다 먼저 고를 수 있다. 줄거리 칸만 제목을 누르거나 쓰면 그 아래에 펴진다(위 칸이 밀리지 않게).
/// 그릇에 회차가 이미 있으면(`serial`) 회차가 먼저다. 연재는 같은 그릇에 회차를 이어 더한다.
fn new_li(w: &W<'_>, serial: bool) -> String {
    let first = if w.shelf {
        "character"
    } else if serial {
        "episode"
    } else if w.at == w.root {
        "chapter"
    } else {
        "scene"
    };
    // 자료집에는 시트만 만든다. 원고에는 아이템·설정을 새로 만들지 않는다(자료집에 둔다)
    let sheet = |v: &str| SHEET_ROLES.iter().any(|s| s.0 == v);
    let options: String = MS_ROLES
        .iter()
        .zip(ROLE_WORDS)
        .filter(|(v, _)| if w.shelf { sheet(v) } else { !matches!(**v, "item" | "lore") })
        .map(|(v, word)| format!(r#"<option value="{v}"{}>{word}</option>"#, if *v == first { " selected" } else { "" }))
        .collect();
    let iplus = icon("plus");
    format!(
        r#"<li class="wnew"><form class="wadd fields" data-parent="{}"><input type="text" name="title" maxlength="200" placeholder="{new}" aria-label="{new}" required><span class="row"><select name="role" aria-label="종류">{options}</select><button type="submit" class="pri" aria-label="추가">{iplus}</button></span><textarea name="synopsis" rows="2" maxlength="{SUMMARY_MAX}" placeholder="줄거리 (없어도 돼요)" aria-label="줄거리"></textarea>{SAID}</form></li>"#,
        e(w.at),
        new = if w.shelf { "새 시트 이름" } else { "새 글 제목" }
    )
}

/// 카드 판. 끝에 새 글 칸이 있다.
fn cards(w: &W<'_>) -> R<String> {
    let (mut lis, mut serial, mut n) = (String::new(), false, 0);
    if let Some(level) = cli::get_key(w.levels, w.at)? {
        for r in items(at(level, "items")?)? {
            if !shut(r)? {
                n += 1;
                lis += &match band(w, r)? {
                    Some(b) => b,
                    None => card_li(w, r, n)?,
                };
                serial |= is(get(r, "role")?, "episode");
            }
        }
    }
    // 빈 원고: 장 하나와 장면 하나를 만들고 바로 본문을 여는 단추 하나(write.js 의 first). 새 글 칸은 그 아래 그대로다
    let first = if n == 0 && w.at == w.root && !w.shelf {
        format!(
            r#"<div class="card wfirst" data-root="{}"><p>아직 글이 없어요. 장 하나와 장면 하나를 만들고 바로 쓰기 시작해요.</p><button type="button" class="pri" data-wfirst>첫 장면 쓰기</button>{SAID}</div>"#,
            e(w.root)
        )
    } else {
        String::new()
    };
    Ok(format!(r#"{first}<ul class="wcards" data-parent="{}">{lis}{}</ul>"#, e(w.at), new_li(w, serial)))
}

/// 틀 「원고 글」의 칸 정의 하나.
fn frame_prop<'a>(types: &'a Value, name: &str) -> R<Option<&'a Value>> {
    for t in items(types)? {
        if !is(get(t, "name")?, MS_TYPE) {
            continue;
        }
        for p in items(get(t, "props")?).unwrap_or(&[]) {
            if is(get(p, "name")?, name) {
                return Ok(Some(p));
            }
        }
    }
    Ok(None)
}

/// 틀 「원고 글」의 고르는 칸 선택지.
pub(super) fn choices(types: &Value, name: &str) -> R<Vec<String>> {
    Ok(match frame_prop(types, name)? {
        Some(p) => items(get(p, "options")?).unwrap_or(&[]).iter().map(str_of).collect(),
        None => Vec::new(),
    })
}

fn pick_row(label: &str, name: &str, now: &str, mut options: Vec<String>) -> String {
    if !now.is_empty() && !options.iter().any(|o| o == now) {
        options.push(now.to_owned());
    }
    let sel = |on: bool| if on { " selected" } else { "" };
    let mut opts = format!(r#"<option value=""{}>없음</option>"#, sel(now.is_empty()));
    for o in &options {
        opts += &format!(r#"<option value="{}"{}>{}</option>"#, e(o), sel(o == now), e(o));
    }
    format!(r#"<label>{label} {}<select name="{name}" hidden>{opts}</select></label>"#, val(now))
}

fn text_row(label: &str, name: &str, now: &str, most: usize, more: &str) -> String {
    format!(r#"<label>{label} {}<input type="text" name="{name}" maxlength="{most}" value="{}"{more} hidden></label>"#, val(now), e(now))
}

fn area_row(label: &str, name: &str, now: &str, rows: u8, most: usize) -> String {
    format!(r#"<label>{label} {}<textarea name="{name}" rows="{rows}" maxlength="{most}" hidden>{}</textarea></label>"#, val(now), e(now))
}

/// 가운데 본문(제목 위 한 줄 → 제목 → 줄거리 → 본문 → 글자 수 줄)과 패널의 정보 칸(라벨, 상태 …). 칸마다 벗어나면 그 칸만 `ms-set` 으로 저장한다(edit.js).
/// 본문이 4만 자(NOTE_MAX)를 넘으면 화면에서는 읽기만 한다.
fn editor(it: &Value, count: &Value, types: &Value, more: &str, daily: &Value) -> R<(String, String)> {
    let (id, version) = (id_of(it, "id")?, id_of(it, "version")?);
    let title = s_of(at(it, "title")?)?;
    let raw = text_or(at(it, "body")?, "")?;
    let whole = whole_body(it)?;
    let props = get(it, "props")?;
    let p = |k: &str| -> R<String> { Ok(if matches!(props, Value::Dict(_)) { str_or(get(props, k)?) } else { String::new() }) };
    let body = if whole {
        let live = if raw.is_empty() { String::new() } else { mdhtml::render_live(&raw, None) };
        let (v, t) = if raw.is_empty() { (r#" empty" hidden"#, "") } else { (r#"""#, " hidden") };
        format!(
            r#"<div class="docbody"><div class="val md{v} tabindex="0" role="button" aria-label="본문 수정">{}</div><textarea name="body" rows="16" maxlength="{NOTE_MAX}" placeholder="여기에 쓰기 시작"{t}>{}</textarea></div>"#,
            if raw.is_empty() { "눌러서 쓰기 시작" } else { &live },
            e(&raw)
        )
    } else {
        format!(
            r#"<p class="m">{} <a href="/item/{id}">전체 보기</a></p><div class="md">{}</div>"#,
            e(LONG_BODY),
            mdhtml::render(&raw, None, false, true, "")
        )
    };
    let target = str_or(get(count, "target")?);
    // 공백 포함 글자 수(062)가 먼저다. 회차는 목표(글에 적은 값 → 원고의 기본값 → 5,000자)와 채운 만큼의 막대가 붙는다.
    // 쓰는 동안에는 write.js 가 .wsp, .wns, 막대를 바로 고쳐 센다. 옛 API 의 답에는 이 수가 없어 예전 줄 그대로다
    let (sp, goal) = (get(count, "chars_sp")?, get(count, "target_chars")?);
    let (mut tally, mut meter) = (Vec::new(), String::new());
    if matches!(sp, Value::Null) {
        tally.push(format!("{}자", int_of(at(count, "chars")?)?));
    } else {
        let aim = if truthy(goal) { format!(" / 목표 {}자", grouped(goal)?) } else { String::new() };
        tally.push(format!(r#"공백 포함 <b class="wsp">{}</b>자{aim}"#, grouped(sp)?));
        tally.push(format!(r#"공백 빼고 <span class="wns">{}</span>자"#, grouped(at(count, "chars")?)?));
        let today = today_word(daily, it, sp)?;
        if !today.is_empty() {
            tally.push(today);
        }
        let below = get(count, "total_chars_sp")?;
        if truthy(below) && num(below)? > num(sp)? {
            tally.push(format!("하위 포함 {}자", grouped(below)?));
        }
        if truthy(goal) {
            meter = format!(
                r#"<progress class="wprog{}" max="{}" value="{}" aria-label="목표 대비 글자 수"></progress>"#,
                if num(sp)? >= num(goal)? { " full" } else { "" },
                int_of(goal)?,
                int_of(sp)?
            );
        }
    }
    tally.push(format!("단어 {}", int_of(at(count, "words")?)?));
    if !target.is_empty() {
        tally.push(format!("{}목표 {}", if matches!(sp, Value::Null) { "" } else { "단어 " }, e(&target)));
    }
    let (label, state, include) = (p("label")?, p("scene_status")?, p("include")?);
    let episode = is(get(props, "role")?, "episode");
    // 회차만의 칸. 목표 글자를 비워 두면 원고의 기본값을 따른다(그 값이 흐린 글로 보인다)
    let serial = if episode {
        let aim = if truthy(goal) {
            format!(r#" inputmode="numeric" placeholder="공백 포함 {}""#, int_of(goal)?)
        } else {
            r#" inputmode="numeric""#.to_owned()
        };
        [
            text_row("회차", "episode_no", &p("episode_no")?, 7, r#" inputmode="numeric" placeholder="몇 화""#),
            text_row("목표 글자", "target_chars", &p("target_chars")?, 7, &aim),
            text_row("발행일", "published_at", &p("published_at")?, 10, r#" placeholder="2026-01-31""#),
        ]
        .concat()
    } else {
        String::new()
    };
    let tags = joined(at(it, "tags")?, ", ")?;
    // 줄거리는 카드에 보이는 그 줄이라 본문 위에 둔다(2026-11-28). 패널은 처음에 AI 칸이라 정보 칸에 두면 찾기 어렵다
    let synopsis = area_row("줄거리", "synopsis", &p("synopsis")?, 3, SUMMARY_MAX);
    let rows = [
        serial,
        pick_row("라벨", "label", &label, choices(types, "label")?),
        pick_row("진행", "scene_status", &state, choices(types, "scene_status")?),
        pick_row("포함", "include", &include, choices(types, "include")?),
        text_row("시점", "pov", &p("pov")?, 200, ""),
        text_row("장소", "place", &p("place")?, 200, ""),
        text_row("날짜", "story_date", &p("story_date")?, 10, r#" placeholder="2026-01-31""#),
        text_row("목표", "target_words", &p("target_words")?, 7, r#" inputmode="numeric" placeholder="단어 수""#),
        area_row("노트", "notes", &p("notes")?, 4, LOG_MAX),
        text_row("태그", "tag_list", &tags, 400, r#" placeholder="쉼표로 구분""#),
    ]
    .concat();
    let ep = ep_word(props)?;
    let brief = some_of(&[if ep.is_empty() { role_word(get(props, "role")?) } else { &ep }, &label, &state, &include], " | ");
    let gone = shut(it)?;
    let act = if gone { ("restore", "복원") } else { ("drop", "휴지통으로") };
    // 제목 위 한 줄(몇 화 · 라벨 · 진행 · 포함). 글자 수와 목표 막대는 본문 아래에 붙어 쓰는 동안 늘 보인다
    let eye = if brief.is_empty() { String::new() } else { format!(r#"<p class="weye m">{}</p>"#, e(&brief)) };
    let mid = format!(
        r#"{eye}<div class="dochead"><h1 class="ttl" tabindex="0" role="button" aria-label="제목 수정">{}</h1></div><form class="iedit doc fields" data-id="{id}" data-version="{version}" data-op="ms-set"><label class="ttl" hidden>제목 {}<input type="text" name="title" maxlength="200" value="{}" hidden></label>{SAID}<div class="wsyn fields">{synopsis}</div>{body}<div class="wfoot"><p class="m wcount">{}</p>{meter}</div></form><div class="iacts" data-id="{id}" data-version="{version}" data-kind="note"><button type="button" data-iop="{}">{}</button>{more}{SAID}</div>"#,
        e(title),
        val(title),
        e(title),
        tally.join(" | "),
        act.0,
        act.1
    );
    // 정보 칸(오른쪽 패널). 본문과 같은 글의 칸이라 같은 `ms-set` 으로 칸마다 저장한다(판 번호는 edit.js 가 두 form 에 같이 올린다)
    let info = format!(
        r#"<form class="iedit fields" data-id="{id}" data-version="{version}" data-op="ms-set">{SAID}<div class="pbox">{rows}</div></form>"#
    );
    Ok((mid, info))
}

fn one_line(v: &Value) -> R<String> {
    if !truthy(v) {
        return Ok("없음".to_owned());
    }
    let synopsis = str_or(get(v, "synopsis")?);
    Ok(format!("{}{}", es(v, "title")?, if synopsis.is_empty() { String::new() } else { format!(" - {}", e(&synopsis)) }))
}

fn status_word(status: &Value) -> &'static str {
    if is(status, "open") {
        "대기"
    } else if is(status, "accepted") {
        "반영됨"
    } else {
        "거절됨"
    }
}

/// 닫힌 제안을 누가 닫았는지. 넣은 제안은 넣기 전 글을 담은 스냅샷 번호가 따라온다.
fn decided(p: &Value) -> R<String> {
    let status = at(p, "status")?;
    if is(status, "open") {
        return Ok(String::new());
    }
    let snap = get(p, "snapshot_id")?;
    Ok(format!(
        "{} {} | {}{}",
        if is(status, "accepted") { "반영한 사람" } else { "거절한 사람" },
        e(&str_or(get(p, "decided_by")?)),
        short_time(get(p, "decided_at")?)?,
        if truthy(snap) { format!(" | 반영 전 글은 스냅샷 #{}", int_of(snap)?) } else { String::new() }
    ))
}

/// 제안 한 줄. 펼치면 메모와 글자 수, 닫은 사람이 보인다. 「비교」는 가운데에 비교 화면을 편다(닫힌 제안은 「보기」).
fn proposal_li(w: &W<'_>, p: &Value, shown: &str) -> R<String> {
    let status = at(p, "status")?;
    let id = id_of(p, "id")?;
    let field = if is(at(p, "field")?, "synopsis") { "줄거리" } else { "본문" };
    let note = str_or(get(p, "note")?);
    let stale = if is(status, "open") && truthy(get(p, "stale")?) { " | 그 뒤 글이 바뀌었어요" } else { "" };
    let by = decided(p)?;
    let by = if by.is_empty() { by } else { format!(r#"<p class="m">{by}</p>"#) };
    Ok(format!(
        r#"<li><details class="wp" data-status="{}"{}><summary>#{id} {field} <span class="badge">{}</span> <span class="m">{} | {}</span></summary><p>{}</p><p class="m">{}자 -> {}자{stale}</p>{by}<a class="wgo" href="{}&amp;compare={id}"{}>{}</a></details></li>"#,
        e(&str_of(status)),
        if id == shown { " open" } else { "" },
        status_word(status),
        e(&str_or(get(p, "actor")?)),
        short_time(at(p, "created_at")?)?,
        if note.is_empty() { "메모 없음".to_owned() } else { e(&note) },
        int_of(at(p, "before_chars")?)?,
        int_of(at(p, "proposed_chars")?)?,
        href(w.root, w.at, "text"),
        if id == shown { r#" aria-current="true""# } else { "" },
        if is(status, "open") { "비교" } else { "보기" }
    ))
}

/// 스냅샷의 이름. 이름 없이 저장한 것은 「이름 없음」이다.
fn snap_name(s: &Value) -> R<String> {
    let label = str_or(get(s, "label")?);
    Ok(if label.is_empty() { "이름 없음".to_owned() } else { e(&label) })
}

/// 가운데의 스냅샷 비교. `s` 는 `/ms/snapshot/compare` 에 왼쪽 스냅샷의 글 `before_text`(긴 글은 없다)와 고른 스냅샷 `picked` 를 얹은 것이다.
/// `to` 가 지금 글이면 왼쪽이 스냅샷, 오른쪽이 지금 글이다. 「되돌리기」(`ms-restore`)는 본문을 스냅샷의 것으로 바꾼다. API 가 지금 글을 스냅샷으로 먼저 남긴다.
/// 제목과 정보 칸은 되돌리지 않는다. 지금 글과 같으면 단추가 없다.
/// `to` 가 다른 스냅샷이면(주소의 `with`) 먼저 남긴 것이 왼쪽, 나중 것이 오른쪽이고 읽기만 한다(되돌리기는 지금 글과 비교할 때만).
/// 스냅샷이 둘 이상이면 「비교 대상」에서 지금 글이나 다른 스냅샷을 고른다(write.js 가 그 주소로 간다).
fn snap_compare(w: &W<'_>, it: &Value, s: &Value, list: &Value) -> R<String> {
    let (id, version) = (id_of(it, "id")?, id_of(it, "version")?);
    let (from, to) = (at(s, "from")?, at(s, "to")?);
    let two = truthy(get(to, "id")?);
    let picked = match get(s, "picked")? {
        Value::Null => id_of(from, "id")?,
        v => str_of(v),
    };
    let other = if !two {
        String::new()
    } else if id_of(from, "id")? == picked {
        id_of(to, "id")?
    } else {
        id_of(from, "id")?
    };
    let back = href(w.root, w.at, "text");
    let pieces = items(at(s, "pieces")?)?;
    let marks = get(s, "marks")?;
    let rows = match get(s, "before_text")? {
        Value::Str(before) => diff_rows(before, pieces, marks, false)?,
        _ => pieces.iter().enumerate().map(|(k, p)| piece_row(p, marks_at(marks, k), false)).collect::<R<String>>()?,
    };
    let same = pieces.is_empty();
    let acts = match (two, same) {
        (true, true) => r#"<p class="m">두 스냅샷이 같아요.</p>"#.to_owned(),
        (true, false) => String::new(),
        (false, true) => r#"<p class="m">지금 글과 같아요.</p>"#.to_owned(),
        (false, false) => format!(
            r#"<div class="cacts"><button type="button" class="crest">이 스냅샷으로 되돌리기</button><span class="m">지금 글은 스냅샷으로 남아요.</span>{SAID}</div>"#
        ),
    };
    let named = |x: &Value| -> R<String> { Ok(format!("#{} {} | {}", id_of(x, "id")?, snap_name(x)?, short_time(at(x, "taken_at")?)?)) };
    let others: Vec<&Value> = match list {
        Value::List(rows) => rows.iter().filter(|x| id_of(x, "id").is_ok_and(|x| x != picked)).collect(),
        _ => Vec::new(),
    };
    let with = if others.is_empty() {
        String::new()
    } else {
        let mut opts = format!(r#"<option value=""{}>지금 글</option>"#, if two { "" } else { " selected" });
        for x in others {
            let xid = id_of(x, "id")?;
            opts += &format!(r#"<option value="{xid}"{}>{}</option>"#, if xid == other { " selected" } else { "" }, named(x)?);
        }
        format!(r#"<label class="cwith fields">비교 대상 <select data-href="{back}&amp;snap={picked}">{opts}</select></label>"#)
    };
    let (head, meta, cols) = if two {
        (
            format!("스냅샷 #{} | #{}", id_of(from, "id")?, id_of(to, "id")?),
            String::new(),
            format!("<b>{}</b><b>{}</b>", named(from)?, named(to)?),
        )
    } else {
        (
            format!("스냅샷 #{picked}"),
            format!(
                r#"<p class="m">{} | {} | {}</p>"#,
                snap_name(from)?,
                e(&str_or(get(from, "actor")?)),
                short_time(at(from, "taken_at")?)?
            ),
            "<b>스냅샷</b><b>지금 글</b>".to_owned(),
        )
    };
    Ok(format!(
        r#"<section class="wcmp snap{}" data-id="{id}" data-version="{version}" data-snapshot="{picked}" data-back="{back}" aria-label="스냅샷 비교"><div class="chead"><h1>{head}</h1><a class="wgo" href="{back}" aria-label="닫기">{}</a></div>{meta}{with}<div class="ccols" aria-hidden="true">{cols}</div>{rows}{acts}</section>"#,
        if two { " two" } else { "" },
        icon("x"),
    ))
}

/// 스냅샷 칸. 지금 글을 스냅샷으로 저장하고(`ms-snap`), 줄을 누르면 가운데에 그 스냅샷과 지금 글의 비교가 펴진다.
/// 줄 끝의 연필은 이름만 바꾼다(`ms-snap-name`, write.js 가 그 줄에 칸을 편다). 이름 있는 것과 없는 것이 섞여 있으면 「이름 있는 것만」으로 거른다(기기에 남는다).
/// 1200px 이상은 오른쪽 패널의 한 칸이고, 그 아래는 본문 아래 「스냅샷」 단추로 그 줄 밑에 펼친다(비교를 연 동안은 `data-open` 으로 펴 둔다).
fn snaps(w: &W<'_>, it: &Value, list: &Value, shown: &str, tabs: &[(&str, &str)]) -> R<String> {
    let id = id_of(it, "id")?;
    let rows = if truthy(list) { items(list)? } else { &[] };
    let li = |s: &Value| -> R<String> {
        let sid = id_of(s, "id")?;
        let label = str_or(get(s, "label")?);
        Ok(format!(
            r#"<li{}><a href="{}&amp;snap={sid}"{}><b>#{sid} {}</b><span class="m">{} | {} | {}자</span></a><button type="button" class="wsren" data-snapshot="{sid}" data-label="{}" aria-label="이름 바꾸기" title="이름 바꾸기">{}</button></li>"#,
            if label.is_empty() { "" } else { " data-named" },
            href(w.root, w.at, "text"),
            if sid == shown { r#" aria-current="true""# } else { "" },
            snap_name(s)?,
            short_time(at(s, "taken_at")?)?,
            e(&str_or(get(s, "actor")?)),
            grouped(at(s, "chars")?)?,
            e(&label),
            icon("pencil")
        ))
    };
    let mut named = 0;
    for s in rows {
        named += usize::from(!str_or(get(s, "label")?).is_empty());
    }
    let filter =
        if named > 0 && named < rows.len() { r#"<label class="wnamed"><input type="checkbox"> 이름 있는 것만</label>"# } else { "" };
    let list = listed(rows, li, "아직 없어요")?;
    Ok(format!(
        r#"<aside class="wsnap" aria-label="스냅샷" data-id="{id}"{}>{}<form class="wsnapf fields" data-id="{id}"><input type="text" name="note" maxlength="200" placeholder="이름 (없어도 돼요)" aria-label="스냅샷 이름"><button type="submit">지금 글 저장</button>{SAID}</form>{filter}<div class="wsnaps">{list}</div></aside>"#,
        if shown.is_empty() { "" } else { " data-open" },
        side_head("스냅샷", tabs)
    ))
}

/// 가운데의 비교 화면. `p` 는 `/ms/proposal?full=1`, `it` 은 지금 글이다.
/// 열린 제안은 조각마다 골라 「넣기」(`ms-accept`, API 가 스냅샷을 먼저 남긴다)나 「거절」(`ms-reject`)을 한다(write.js).
/// 제안 뒤에 글이 바뀌었으면(`stale`) 넣지 못한다. 지금 글과 제안을 통째로 나란히 보여 주고 거절만 둔다.
/// 닫힌 제안은 읽기만 한다. 고르는 동안에는 `.comparing` 이라 1분 새로 고침이 쉰다(refresh.js 의 busy).
fn compare(w: &W<'_>, it: &Value, p: &Value) -> R<String> {
    let (id, version, pid) = (id_of(it, "id")?, id_of(it, "version")?, id_of(p, "id")?);
    let status = at(p, "status")?;
    let synopsis = is(at(p, "field")?, "synopsis");
    let (open, stale) = (is(status, "open"), truthy(get(p, "stale")?));
    let back = href(w.root, w.at, "text");
    let before = s_of(at(p, "before_text")?)?;
    let pieces = items(at(p, "pieces")?)?;
    let rows = if open && stale {
        // 넣지 않고 지금 글을 다시 보여 준다
        let props = get(it, "props")?;
        let now = if !synopsis {
            text_or(at(it, "body")?, "")?
        } else if matches!(props, Value::Dict(_)) {
            str_or(get(props, "synopsis")?)
        } else {
            String::new()
        };
        let then = s_of(at(p, "proposed_text")?)?;
        format!(
            r#"<div class="cpiece whole">{}{}</div>"#,
            side("cold", &now, usize::from(!now.is_empty())),
            side("cnew", then, usize::from(!then.is_empty()))
        )
    } else {
        diff_rows(before, pieces, get(p, "marks")?, open)?
    };
    let warn = if open && stale {
        format!(
            r#"<p class="cwarn" role="alert">이 제안을 만든 뒤에 글이 바뀌었어요(제안은 버전 {}, 지금은 버전 {version}). 그대로 반영하면 그사이 수정한 글을 덮어쓰게 되어 반영하지 않아요. 본문은 그대로예요. 봇에게 지금 글로 다시 제안해 달라고 하거나 이 제안을 거절해 주세요.</p>"#,
            int_of(at(p, "base_version")?)?
        )
    } else {
        String::new()
    };
    let acts = match (open, stale) {
        (true, false) => format!(
            r#"<div class="cacts"><button type="button" class="cin pri">모두 반영</button><button type="button" class="crej">거절</button><span class="m">반영 전 글은 스냅샷으로 남아요.</span>{SAID}</div>"#
        ),
        (true, true) => format!(r#"<div class="cacts"><button type="button" class="crej">거절</button>{SAID}</div>"#),
        _ => String::new(),
    };
    let note = str_or(get(p, "note")?);
    let trail = some_of(
        &[
            if synopsis { "줄거리" } else { "본문" },
            &format!("제안한 사람 {} | {}", e(&str_or(get(p, "actor")?)), short_time(at(p, "created_at")?)?),
            &decided(p)?,
        ],
        " | ",
    );
    let ix = icon("x");
    Ok(format!(
        r#"<section class="wcmp{}" data-id="{id}" data-version="{version}" data-proposal="{pid}" data-back="{back}" aria-label="제안 비교"><div class="chead"><h1>제안 #{pid} <span class="badge">{}</span></h1><a class="wgo" href="{back}" aria-label="닫기">{ix}</a></div><p class="m">{trail}</p>{}{warn}<div class="ccols" aria-hidden="true"><b>{}</b><b>제안</b></div>{rows}{acts}</section>"#,
        if !open {
            " was"
        } else if stale {
            ""
        } else {
            " comparing"
        },
        status_word(status),
        if note.is_empty() { String::new() } else { format!(r#"<p class="cnote">{}</p>"#, e(&note)) },
        if open { "지금 글" } else { "제안 때의 글" }
    ))
}

/// 오른쪽 AI 칸. 화면에는 모델이 없어서 일을 고르면 봇에게 줄 명령을 보여 주고, 봇이 준 글을 붙여 넣으면 제안(`ms-propose`)으로 올린다.
/// 봇이 CLI 로 올린 제안도 같은 목록에 나온다. 본문은 제안만으로는 바뀌지 않는다.
/// 지적 한 줄(073). 문장을 누르면 본문에서 그 문장이 선택된다(write.js). 본문에 그 문장이 더는 없으면 누를 수 없고 「글이 바뀌었어요」가 붙는다.
/// 「고침」「넘김」은 사람이 누르는 표시이고 본문은 바뀌지 않는다. 닫은 지적은 「다시 열기」로 되돌린다.
fn finding_li(f: &Value) -> R<String> {
    let id = id_of(f, "id")?;
    let open = is(at(f, "status")?, "open");
    let kind = at(f, "kind")?;
    let kind = FINDING_KINDS.iter().find(|k| is(kind, k.0)).map_or("지적", |k| k.1);
    let quote = e(&str_of(at(f, "quote")?));
    let note = str_or(get(f, "note")?);
    let note = if note.is_empty() { String::new() } else { format!("<p>{}</p>", e(&note)) };
    let against = str_or(get(f, "against_title")?);
    let against = if against.is_empty() { String::new() } else { format!("'{}'와 어긋남 | ", e(&against)) };
    let by = format!(r#"<p class="m">{against}{} | {}</p>"#, e(&str_or(get(f, "actor")?)), short_time(at(f, "created_at")?)?);
    if !open {
        return Ok(format!(
            r#"<li class="wfind" data-finding="{id}"><p class="wfq"><span class="badge">{kind}</span> {quote}</p>{note}<p class="m">{} | {} | {}</p><div class="wfact"><button type="button" data-fmark="open">다시 열기</button></div></li>"#,
            if is(at(f, "status")?, "fixed") { "고침" } else { "넘김" },
            e(&str_or(get(f, "decided_by")?)),
            short_time(get(f, "decided_at")?)?
        ));
    }
    let head = if truthy(get(f, "found")?) {
        format!(r#"<button type="button" class="wfq" data-quote="{quote}"><span class="badge">{kind}</span> {quote}</button>"#)
    } else {
        format!(r#"<p class="wfq"><span class="badge">{kind}</span> {quote}</p><p class="m wlost">글이 바뀌었어요</p>"#)
    };
    Ok(format!(
        r#"<li class="wfind" data-finding="{id}">{head}{note}{by}<div class="wfact"><button type="button" data-fmark="fixed">고침</button><button type="button" data-fmark="skipped">넘김</button></div></li>"#
    ))
}

/// AI 칸의 지적 목록. 열린 것이 위에 본문 차례로 오고(API 가 준 차례 그대로) 닫은 것은 접어 둔다. 073 전의 API 면 칸이 없다.
fn findings_html(id: &str, findings: &Value, empty: &str) -> R<String> {
    if !matches!(findings, Value::List(_)) {
        return Ok(String::new());
    }
    let (open, done): (Vec<&Value>, Vec<&Value>) = items(findings)?.iter().partition(|f| get(f, "status").is_ok_and(|s| is(s, "open")));
    let list = listed(&open, |f| finding_li(f), empty)?;
    let closed = if done.is_empty() {
        String::new()
    } else {
        format!(
            r#"<details class="wfdone" id="wfdone"><summary>닫은 지적 {}</summary>{}</details>"#,
            done.len(),
            listed(&done, |f| finding_li(f), "")?
        )
    };
    Ok(format!(r#"<h3>지적 <span class="m">{}</span></h3><div class="wfinds" data-id="{id}">{list}{closed}{SAID}</div>"#, open.len()))
}

/// 「맡기기」가 고르는 일 하나. `key` 는 실행기(engram-agent)·API 와 같은 값이다.
/// 일관성 검사는 지적으로, 나머지는 제안으로 올라온다(본문은 그대로, 사용자가 수락·거절).
struct RunJob {
    key: &'static str,
    name: &'static str,
    /// 「…끝났어요」 「지난번 …에 실패했어요」의 앞
    done: &'static str,
    short: &'static str,
    busy: &'static str,
}
const RUN_JOBS: [RunJob; 4] = [
    RunJob {
        key: "polish", name: "다듬기", done: "다듬기가", short: "다듬기", busy: "다듬는 중이에요. 끝나면 위 제안에 올라와요."
    },
    RunJob {
        key: "continue",
        name: "이어 쓰기",
        done: "이어 쓰기가",
        short: "이어 쓰기",
        busy: "이어 쓰는 중이에요. 끝나면 위 제안에 올라와요.",
    },
    RunJob {
        key: "synopsis",
        name: "장면 요약",
        done: "장면 요약이",
        short: "장면 요약",
        busy: "요약하는 중이에요. 끝나면 위 제안에 올라와요.",
    },
    RunJob {
        key: "check", name: "일관성 검사", done: "검사가", short: "검사", busy: "검사하는 중이에요. 끝나면 위 지적에 올라와요."
    },
];

/// 원고 자리를 맡은 담당(`agent.assign_list` 의 한 줄)과 그 엔진. 담당 목록을 못 읽었으면 None(칸을 숨긴다).
fn ms_seat(assign: &Value) -> R<Option<(Option<&Value>, String)>> {
    let Value::List(rows) = assign else { return Ok(None) };
    let row = rows.iter().find(|r| get(r, "module").is_ok_and(|m| is(m, "manuscript")));
    let engine = match row {
        Some(r) => str_or(get(r, "engine")?),
        None => "off".to_owned(),
    };
    Ok(Some((row, engine)))
}

/// 맥의 실행기가 맡는 담당(claude·gemini)이 있으면 제안·지적이 비었을 때 「맡기기」로 이끈다.
fn ai_empty(assign: &Value) -> R<&'static str> {
    Ok(match ms_seat(assign)? {
        Some((_, engine)) if matches!(engine.as_str(), "claude" | "gemini") => "'맡기기'를 누르면 여기에 생겨요",
        _ => "아직 없어요",
    })
}

/// 「맡기기」 칸: /ai 에서 정한 원고 담당과 이 글에 맡긴 마지막 일. 담당 목록이 없으면(AI 담당 모듈이 빌드에 없거나 꺼짐, 옛 API) 칸을 숨긴다.
/// 일(다듬기·이어 쓰기·장면 요약·일관성 검사)을 골라 누르면 agent.jobs 에 들어가고, 맥의 engram-agent jobs 가 1분 안에 집어 제안이나 지적으로 올린다.
/// `open` 은 (열린 제안 수, 열린 지적 수)다.
fn run_box(id: &str, assign: &Value, jobs: &Value, open: (usize, usize)) -> R<String> {
    let Some((row, engine)) = ms_seat(assign)? else { return Ok(String::new()) };
    let who = match engine.as_str() {
        "claude" | "gemini" => {
            let r = row.ok_or_else(|| crash("assign"))?;
            let (model, effort) = (str_or(get(r, "model")?), str_or(get(r, "effort")?));
            let extra: String =
                [model.as_str(), super::effort_name(&effort)].iter().filter(|x| !x.is_empty()).map(|x| format!(" | {}", e(x))).collect();
            format!("<b>{}</b>{extra}", e(super::engine_name(&engine)))
        }
        "grok" => return Ok(r#"<div class="wrun"><p class="m">원고는 박스 봇이 맡아요. 아래 '봇에게 요청'을 써요.</p></div>"#.to_owned()),
        _ => return Ok(r#"<div class="wrun"><p class="m">맡은 AI가 없어요. <a href="/ai">AI 담당</a>에서 정해요.</p></div>"#.to_owned()),
    };
    let last = match jobs {
        Value::List(j) => j.first(),
        _ => None,
    };
    let field = |k: &str| last.map(|j| str_or(get(j, k).unwrap_or(&Value::Null))).unwrap_or_default();
    let state = field("state");
    // 옛 줄(종류가 없음)은 일관성 검사다
    let kind = field("kind");
    let job = RUN_JOBS.iter().find(|j| j.key == kind).unwrap_or(&RUN_JOBS[3]);
    let busy = matches!(state.as_str(), "queued" | "running");
    let note = match state.as_str() {
        "queued" => "기다리는 중이에요. 맥이 1분 안에 시작해요.".to_owned(),
        "running" => job.busy.to_owned(),
        "done" => {
            // 몇 시에 끝났는지와 지금 열린 제안·지적 수. 0 이면 고칠 곳을 못 찾은 것(검사는 같은 지적이 이미 있으면 새로 올리지 않는다)
            let at: String = field("finished_at").chars().skip(11).take(5).collect();
            let at = if at.len() == 5 { format!(" ({at})") } else { String::new() };
            let d = job.done;
            match (job.key, if job.key == "check" { open.1 } else { open.0 }) {
                ("check", 0) => format!("{d} 끝났어요{at}. 고칠 곳을 못 찾았어요."),
                ("check", n) => format!("{d} 끝났어요{at}. 위 지적 {n}개를 봐요."),
                (_, 0) => format!("{d} 끝났어요{at}. 바꿀 곳이 없었어요."),
                (_, n) => format!("{d} 끝났어요{at}. 위 제안 {n}개를 봐요."),
            }
        }
        "failed" => {
            let why = field("error");
            if why.is_empty() {
                format!("지난번 {}에 실패했어요.", job.short)
            } else {
                format!("지난번 {}에 실패했어요: {}", job.short, e(&why))
            }
        }
        _ => String::new(),
    };
    // 고르는 칸은 지난번에 맡긴 일이 먼저 골라져 있다(처음이면 다듬기)
    let chosen = if last.is_some() { job.key } else { "polish" };
    let options: String = RUN_JOBS
        .iter()
        .map(|j| format!(r#"<option value="{}"{}>{}</option>"#, j.key, if j.key == chosen { " selected" } else { "" }, j.name))
        .collect();
    let off = if busy { " disabled" } else { "" };
    Ok(format!(
        r#"<div class="wrun fields" data-scene="{id}"><p class="m">{who}에게 맡겨요</p><select class="wrunk" aria-label="맡길 일"{off}>{options}</select><button type="button" class="wrunb"{off}>맡기기</button><p class="m wrunst" role="status">{note}</p>{SAID}</div>"#
    ))
}

/// `run` 은 「맡기기」 칸이 읽는 (원고 담당 목록, 이 글에 맡긴 일).
fn ai(
    w: &W<'_>,
    scene: &Value,
    proposals: &Value,
    findings: &Value,
    run: (&Value, &Value),
    shown: &str,
    tabs: &[(&str, &str)],
) -> R<String> {
    let head = side_head("AI", tabs);
    if !truthy(scene) {
        return Ok(format!(r#"<aside class="wai" aria-label="AI">{head}<p class="m">장면을 선택하세요.</p></aside>"#));
    }
    let it = at(scene, "item")?;
    let (id, version) = (id_of(it, "id")?, id_of(it, "version")?);
    let jobs: String = AI_JOBS
        .iter()
        .enumerate()
        .map(|(i, (key, name, field, _))| {
            format!(r#"<button type="button" data-ai="{key}" data-field="{field}" aria-pressed="{}">{name}</button>"#, i == 0)
        })
        .collect();
    // 일마다 봇에게 줄 글. 고른 일의 것만 보인다(write.js)
    let asks: String = AI_JOBS
        .iter()
        .enumerate()
        .map(|(i, (key, name, field, ask))| {
            // 일관성 검사는 본문을 고친 제안이 아니라 지적으로 올린다(073)
            let send = if *field == "flag" {
                format!("engram-cli ms flag {id} --version {version} --actor &lt;봇 이름표&gt; --file &lt;지적 JSON 파일&gt;")
            } else {
                let flag = if *field == "synopsis" { " --field synopsis" } else { "" };
                format!(r#"engram-cli ms propose {id} --version {version}{flag} --actor &lt;봇 이름표&gt; --file &lt;글 파일&gt; --note "{name}""#)
            };
            format!(
                r#"<pre class="wcmd" data-ai="{key}"{}>engram-cli ms scene {id}
{}
{send}</pre>"#,
                if i == 0 { "" } else { " hidden" },
                e(ask)
            )
        })
        .collect();
    let props = get(it, "props")?;
    let pov = if matches!(props, Value::Dict(_)) { str_or(get(props, "pov")?) } else { String::new() };
    let sheets: Vec<String> =
        items(at(scene, "sheets")?)?.iter().map(|s| Ok(format!("{} {}", role_word(get(s, "role")?), es(s, "title")?))).collect::<R<_>>()?;
    let context = format!(
        r#"<details class="wctx" id="wctx"><summary>봇이 읽는 문맥</summary><ul><li><b>지금 글</b> {} | {}자 | 버전 {version}</li><li><b>앞</b> {}</li><li><b>뒤</b> {}</li><li><b>시점</b> {}</li><li><b>시트</b> {}</li></ul></details>"#,
        es(it, "title")?,
        int_of(at(at(scene, "count")?, "chars")?)?,
        one_line(at(scene, "prev")?)?,
        one_line(at(scene, "next")?)?,
        if pov.is_empty() { "없음".to_owned() } else { e(&pov) },
        if sheets.is_empty() { "없음".to_owned() } else { sheets.join(", ") }
    );
    let rows = if truthy(proposals) { items(proposals)? } else { &[] };
    // 비었을 때: 맥의 실행기가 맡는 담당이 있으면 「맡기기」로 이끈다
    let empty = ai_empty(run.0)?;
    let list = listed(rows, |p| proposal_li(w, p, shown), empty)?;
    let flags = findings_html(&id, findings, empty)?;
    let opened = |v: &[Value]| v.iter().filter(|f| get(f, "status").is_ok_and(|s| is(s, "open"))).count();
    let open_flags = if matches!(findings, Value::List(_)) { opened(items(findings)?) } else { 0 };
    let run = run_box(&id, run.0, run.1, (opened(rows), open_flags))?;
    let icopy = icon("copy");
    // 받은 제안이 먼저다. 요청하는 법과 직접 올리기는 접어 둔다(제안이 하나도 없으면 요청하는 법을 펴 둔다)
    Ok(format!(
        r#"<aside class="wai" aria-label="AI">{head}<h3 class="wproph">제안 <span class="m">{}</span></h3><div class="wprops">{list}</div><div class="wlive">{flags}{run}</div><details class="wreq" id="wreq"{}><summary>봇에게 요청</summary><div class="wjobs" role="group" aria-label="요청할 일">{jobs}</div>{context}<div class="wask" data-version="{version}"><p class="m">봇에게 이렇게 요청해요</p>{asks}<button type="button" class="wcopy" aria-label="복사">{icopy}</button></div></details><details class="wup" id="wup"><summary>직접 올리기</summary><form class="wprop fields" data-id="{id}" data-version="{version}" data-field="body" data-job="이어 쓰기"><textarea name="text" rows="6" maxlength="{NOTE_MAX}" placeholder="봇이 준 글 전체를 붙여 넣어요" aria-label="제안할 글" required></textarea><input type="text" name="note" maxlength="200" placeholder="메모 (없어도 돼요)" aria-label="메모"><button type="submit" class="pri">제안으로 올리기</button>{SAID}</form></details></aside>"#,
        rows.len(),
        if rows.is_empty() { " open" } else { "" }
    ))
}

/// 오른쪽 패널의 머리. 칸이 둘 이상이면(정보·자료·AI) 고르는 단추가 붙는다(넓은 화면. 좁은 화면은 위 줄의 서랍 단추로 연다).
fn side_head(name: &str, tabs: &[(&str, &str)]) -> String {
    let tabs = if tabs.len() > 1 {
        let buttons: String = tabs
            .iter()
            .map(|(key, word)| format!(r#"<button type="button" data-wside="{key}" aria-pressed="{}">{word}</button>"#, *key == "ai"))
            .collect();
        format!(r#"<div class="wtabs" role="group" aria-label="패널">{buttons}</div>"#)
    } else {
        String::new()
    };
    format!(
        r#"<div class="whead">{tabs}<h2>{name}</h2><button type="button" class="wclose" data-wopen="" aria-label="닫기">{}</button></div>"#,
        icon("x")
    )
}

/// 자료 칸의 시트 한 줄. 누르면 그 자리에서 본문이 펼쳐진다(write.js 가 `?sheet=` 로 읽어 온다. `open` 이 그 시트면 본문이 이미 들어 있다).
/// 글을 골랐으면 「잇기」·「끊기」 단추가 붙는다. 연결 종류는 역할이 정한다. `home` 은 그 시트를 고치는 곳(자료집이나 이 원고)이다.
fn sheet_li(s: &Value, home: &str, from: Option<&str>, open: &Value, badge: bool) -> R<String> {
    let (id, role) = (id_of(s, "id")?, get(s, "role")?);
    let Some(kind) = SHEET_ROLES.iter().find(|r| is(role, r.0)) else { return Ok(String::new()) };
    let linked = get(s, "linked")?;
    let act = match from {
        Some(_) if truthy(linked) => format!(
            r#"<button type="button" class="wlk" data-cut="{}" aria-label="{} 연결 해제">연결 해제</button>"#,
            id_of(linked, "link")?,
            es(s, "title")?
        ),
        Some(_) => format!(
            r#"<button type="button" class="wlk" data-tie="{id}" data-as="{}" aria-label="{} 이 글에 연결">연결</button>"#,
            kind.2,
            es(s, "title")?
        ),
        None => String::new(),
    };
    let summary = str_or(get(s, "summary")?);
    let summary = if summary.is_empty() { String::new() } else { format!(r#"<span class="m">{}</span>"#, e(&summary)) };
    let shown = truthy(open) && id_of(open, "id")? == id;
    let body = if shown {
        let ipen = icon("pencil");
        let raw = text_or(at(open, "body")?, "")?;
        format!(
            r#"{}<p class="m"><a href="/write/{home}?at={id}&amp;view=text" aria-label="수정">{ipen}</a> {}자</p>"#,
            if raw.trim().is_empty() {
                r#"<p class="m">본문이 비어 있어요</p>"#.to_owned()
            } else {
                format!(r#"<div class="md">{}</div>"#, mdhtml::render(&raw, None, false, false, ""))
            },
            grouped(get(s, "chars")?)?
        )
    } else {
        String::new()
    };
    Ok(format!(
        r#"<li class="wsh"><details id="wsh-{id}" data-sheet="{id}"{}><summary>{}<b>{}</b>{summary}</summary><div class="wshb">{body}</div></details>{act}</li>"#,
        if shown { " open" } else { "" },
        if badge { format!(r#"<span class="badge">{}</span>"#, kind.1) } else { String::new() },
        es(s, "title")?
    ))
}

/// 시트를 역할로 묶은 목록(인물, 아이템, 장소, 설정 순). 글을 골랐으면 그 글에 이미 이은 시트는 뺀다(맨 위에 따로 모은다). 하나도 없으면 빈 글자다.
fn sheet_groups(sheets: &[Value], home: &str, from: Option<&str>, open: &Value) -> R<String> {
    let mut out = String::new();
    for (role, word, _) in SHEET_ROLES {
        let mut rows = Vec::new();
        for s in sheets {
            if is(get(s, "role")?, role) && !(from.is_some() && truthy(get(s, "linked")?)) {
                rows.push(s);
            }
        }
        if rows.is_empty() {
            continue;
        }
        let lis: String = rows.iter().map(|s| sheet_li(s, home, from, open, false)).collect::<R<_>>()?;
        out += &format!(r#"<h4>{word} <span class="m">{}</span></h4><ul class="wsheets">{lis}</ul>"#, rows.len());
    }
    Ok(out)
}

/// 오른쪽 자료 칸. `lib` 는 `/ms/library`(고른 글이나 원고), `projects` 는 `/projects?all=1`(이을 수 있는 자료집을 고른다).
/// 맨 위는 이 글에 이은 시트(봇이 이 글을 읽을 때 본문 전체를 함께 읽는다), 그 아래는 자료집마다 나머지 시트다.
/// 쓰기는 `ms-link`(잇기), `unlink`(끊기·떼기), `pnew`(새 자료집)다. 시트를 고치고 더하는 곳은 「자료집 열기」(자료집의 원고 화면)다.
fn library(w: &W<'_>, lib: &Value, projects: &Value, open: &Value, tabs: &[(&str, &str)]) -> R<String> {
    let from = (w.at != w.root).then_some(w.at);
    let shelves = items(at(lib, "libraries")?)?;
    let local = items(at(lib, "local")?)?;
    let mut out = side_head("자료", tabs) + SAID;
    // 열린 시트는 이 원고가 쓰는 시트일 때만 그린다(주소의 번호를 그대로 믿지 않는다)
    let mine = |id: &str| -> R<bool> {
        for group in shelves.iter().map(|b| at(b, "sheets")).chain([Ok(at(lib, "local")?)]) {
            for s in items(group?)? {
                if id_of(s, "id")? == id {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    };
    let open = if truthy(open) && mine(&id_of(open, "id")?)? { open } else { &Value::Null };
    if let Some(from) = from {
        let mut lis = String::new();
        for b in shelves {
            let home = id_of(b, "id")?;
            for s in items(at(b, "sheets")?)? {
                if truthy(get(s, "linked")?) {
                    lis += &sheet_li(s, &home, Some(from), open, true)?;
                }
            }
        }
        for s in local {
            if truthy(get(s, "linked")?) {
                lis += &sheet_li(s, w.root, Some(from), open, true)?;
            }
        }
        out += &if lis.is_empty() {
            r#"<section class="wlg"><h3>이 글에 연결한 자료</h3><p class="m">연결한 자료가 없어요. 연결한 시트는 봇이 전문을 읽어요.</p></section>"#.to_owned()
        } else {
            format!(r#"<section class="wlg"><h3>이 글에 연결한 자료</h3><ul class="wsheets">{lis}</ul></section>"#)
        };
    } else {
        out += r#"<p class="m">글을 선택하면 시트를 연결할 수 있어요.</p>"#;
    }
    for b in shelves {
        let id = id_of(b, "id")?;
        let sheets = items(at(b, "sheets")?)?;
        let others: Vec<String> = items(at(b, "books")?)?.iter().map(|o| es(o, "title")).collect::<R<_>>()?;
        let shared = if others.is_empty() {
            String::new()
        } else {
            format!(r#"<p class="m wshare">함께 쓰는 원고: {}. 시트를 수정하면 여기에도 반영돼요.</p>"#, others.join(", "))
        };
        let groups = sheet_groups(sheets, &id, from, open)?;
        let groups = if sheets.is_empty() {
            r#"<p class="m">시트가 아직 없어요. '자료집 열기'에서 추가해요.</p>"#.to_owned()
        } else if groups.is_empty() {
            r#"<p class="m">시트를 모두 이 글에 연결했어요.</p>"#.to_owned()
        } else {
            groups
        };
        out += &format!(
            r#"<section class="wlg"><div class="wlh"><h3>{}</h3><a class="wgo" href="/write/{id}">자료집 열기</a></div>{shared}{groups}<button type="button" class="wloff" data-cut="{}">이 원고에서 연결 해제</button></section>"#,
            es(b, "title")?,
            id_of(b, "link")?
        );
    }
    if !local.is_empty() {
        let groups = sheet_groups(local, w.root, from, open)?;
        if !groups.is_empty() {
            out += &format!(
                r#"<section class="wlg"><h3>이 원고 안의 시트</h3><p class="m">이 원고 전용. 자료집으로 옮기면 공유돼요.</p>{groups}</section>"#
            );
        }
    }
    // 이을 수 있는 자료집: 틀 「자료집」의 프로젝트 가운데 아직 잇지 않은 것
    let mut options = String::new();
    if truthy(projects) {
        for p in items(projects)? {
            // 「프로젝트 없음」 줄은 id 가 없다. 틀부터 본다
            if !is(get(p, "type")?, MS_SHELF) {
                continue;
            }
            let id = id_of(p, "id")?;
            if !shelves.iter().map(|b| id_of(b, "id")).collect::<R<Vec<_>>>()?.contains(&id) {
                options += &format!(r#"<option value="{id}">{}</option>"#, es(p, "name")?);
            }
        }
    }
    let join = if options.is_empty() {
        String::new()
    } else {
        format!(
            r#"<form class="wljoin fields"><select name="to" aria-label="연결할 자료집">{options}</select><button type="submit" class="pri">연결</button>{SAID}</form>"#
        )
    };
    out += &format!(
        r#"<details class="wladd" id="wladd"{}><summary>자료집 연결</summary>{}{join}<form class="wlnew fields"><input type="text" name="pname" maxlength="200" placeholder="새 자료집 이름" aria-label="새 자료집 이름" required><button type="submit" class="pri">만들어서 연결</button>{SAID}</form></details>"#,
        if shelves.is_empty() { " open" } else { "" },
        if shelves.is_empty() {
            r#"<p class="m">여러 원고가 함께 쓰는 인물, 아이템, 장소, 설정 모음이에요.</p>"#
        } else {
            ""
        }
    );
    Ok(format!(r#"<aside class="wlib" aria-label="자료" data-root="{}" data-at="{}">{out}</aside>"#, e(w.root), e(from.unwrap_or(""))))
}

/// 참조 칸. 이 원고의 다른 글 하나를 옆에 두고 읽는다(읽기 전용, 편집기는 가운데 하나뿐이다).
/// `shown` 은 주소의 `ref` 로 고른 글(`id`, `title`, `chars`, `body`, 없으면 null), `prev` 는 지금 글의 앞 글 id(없으면 null)다.
/// 글은 「글 고르기」의 목록에서 찾아 고르거나 「앞 글」로 고른다. 고른 글은 주소에 남아 다른 글로 가도 그대로다(write.js 가 링크에 `ref` 를 실어 준다).
/// 1200px 이상은 오른쪽 패널의 한 칸이고, 그 아래는 본문 아래 「참조」 단추로 그 줄 밑에 펼친다(글을 고른 동안은 `data-open` 으로 펴 둔다).
fn refer(w: &W<'_>, here: &str, tree: &Value, shown: &Value, prev: &Value, tabs: &[(&str, &str)]) -> R<String> {
    let on = if truthy(shown) { id_of(shown, "id")? } else { String::new() };
    let mut lis = String::new();
    for r in items(at(tree, "items")?)? {
        let id = id_of(r, "id")?;
        if id == w.at || is(get(r, "status")?, "cancelled") {
            continue;
        }
        lis += &format!(
            r#"<li data-depth="{}"><a href="{here}&amp;ref={id}"{}>{}</a></li>"#,
            int_of(at(r, "depth")?)?,
            if id == on { r#" aria-current="true""# } else { "" },
            es(r, "title")?
        );
    }
    let before = match prev {
        Value::Str(p) if *p != on => format!(r#"<a class="wrprev" href="{here}&amp;ref={}">앞 글</a>"#, e(p)),
        _ => String::new(),
    };
    let doc = if truthy(shown) {
        let body = s_of(at(shown, "body")?)?;
        let chars = get(shown, "chars")?;
        format!(
            r#"<article class="wrefdoc"><header><h3>{}</h3>{}<a href="{here}" aria-label="참조 닫기" title="참조 닫기">{}</a></header>{}</article>"#,
            es(shown, "title")?,
            if truthy(chars) { format!(r#"<span class="m">{}자</span>"#, grouped(chars)?) } else { String::new() },
            icon("x"),
            if body.trim().is_empty() {
                r#"<p class="m">본문이 비어 있어요.</p>"#.to_owned()
            } else {
                format!(r#"<div class="md">{}</div>"#, mdhtml::render(body, None, false, false, ""))
            }
        )
    } else {
        r#"<p class="m">옆에 두고 읽을 글을 골라요. 다른 글로 가도 그대로 남아요.</p>"#.to_owned()
    };
    Ok(format!(
        r#"<aside class="wref" aria-label="참조"{}>{}<div class="wrefbar">{before}<details class="wrefpick fields"{}><summary>글 고르기</summary><input type="search" class="wrefq" placeholder="제목으로 찾기" aria-label="참조할 글 찾기"><ul>{lis}</ul></details></div>{doc}</aside>"#,
        if on.is_empty() { "" } else { " data-open" },
        side_head("참조", tabs),
        if on.is_empty() { " open" } else { "" }
    ))
}

/// 가운데의 「이어 보기」. `read` 는 `compile::reading` 의 답이다. 고른 글 아래의 글을 차례대로 잇고 읽기만 한다.
/// 글마다 제목 줄(장·폴더·회차는 큰 제목), 공백 포함 글자 수, 그 글을 고치러 가는 「수정」이 있다.
/// 한 번에 다 싣지 않은 글은 맨 아래 「더 보기」가 다음 글부터 잇는다(주소의 `from`).
fn reader(w: &W<'_>, title: &str, read: &Value) -> R<String> {
    let rows = items(at(read, "items")?)?;
    let here = href(w.root, w.at, "read");
    let mut out = format!(
        r#"<section class="wread" aria-label="이어 보기"><h1>{} <span class="m">글 {} | {}자</span></h1>"#,
        e(title),
        grouped(at(read, "pieces")?)?,
        grouped(at(read, "chars")?)?
    );
    if rows.is_empty() {
        out += r#"<p class="m">이어 볼 글이 없어요. '제외'한 글과 시트는 넣지 않아요.</p>"#;
    }
    if num(at(read, "skipped")?)? > 0 {
        out += &format!(
            r#"<p class="m wrfrom">앞의 글 {}개는 건너뛰었어요. <a href="{here}">처음부터</a></p>"#,
            grouped(at(read, "skipped")?)?
        );
    }
    for r in rows {
        let id = id_of(r, "id")?;
        let h = if truthy(at(r, "head")?) { "h2" } else { "h3" };
        let body = s_of(at(r, "body")?)?;
        // 고른 장 자체는 맨 위 제목이 이미 말한다. 본문이 비었으면 줄을 따로 두지 않는다
        if id == w.at && body.trim().is_empty() {
            continue;
        }
        out += &format!(
            r#"<article class="wpiece" id="r{id}" data-depth="{}"><header><{h}>{}</{h}><span class="m">{}자</span><a href="{}">수정</a></header>{}</article>"#,
            int_of(at(r, "depth")?)?,
            es(r, "title")?,
            grouped(at(r, "chars")?)?,
            href(w.root, &id, "text"),
            if body.trim().is_empty() {
                String::new()
            } else {
                format!(r#"<div class="md">{}</div>"#, mdhtml::render(body, None, false, false, ""))
            }
        );
    }
    if let Value::Str(next) = at(read, "next")? {
        out += &format!(
            r#"<p class="wrnext"><a href="{here}&amp;from={}">더 보기</a><span class="m">남은 글 {}개</span></p>"#,
            e(next),
            grouped(at(read, "left")?)?
        );
    }
    Ok(out + "</section>")
}

/// `(제목, 본문)`. 자료는 `screen::write_view` 가 모은다: `root`, `at`, `view`, `path`(원고 아래부터 고른 글까지), `levels`(그릇 id → `/ms/children`),
/// `scene`(`/ms/scene`, 원고 자체를 골랐으면 null), `types`, `proposals`, `compare`(가운데에 펼 제안 `/ms/proposal?full=1`, 없으면 null),
/// `snapshots`(`/ms/snapshots`, 못 읽었으면 null 이고 스냅샷 칸이 없다), `snap`(가운데에 펼 스냅샷 비교, 없으면 null),
/// `tree`(`/ms/tree`, 그 읽기가 없는 API 면 null). `view` 가 `list` 면 가운데가 「목록」이다(`write_list.rs`).
/// `q`·`find`(목록 보기의 본문 검색어와 `/ms/find` 답, 검색이 아니면 빈 글자와 null).
/// `shelf`(연 것이 자료집인가), `library`(`/ms/library`, 065 전의 API 나 자료집이면 null 이고 자료 칸이 없다), `projects`, `sheet`(자료 칸에서 펼친 시트).
pub fn write_page(d: &Value) -> R<(String, String)> {
    let (root, chosen, view) = (s_of(at(d, "root")?)?, s_of(at(d, "at")?)?, s_of(at(d, "view")?)?);
    let types = at(d, "types")?;
    let colors = match frame_prop(types, "label")? {
        Some(p) => get(p, "colors")?,
        None => &Value::Null,
    };
    let w = W { root, at: chosen, levels: at(d, "levels")?, colors, totals: get(d, "totals")?, shelf: truthy(get(d, "shelf")?) };
    let lib = get(d, "library")?;
    // 오늘 쓴 양과 하루 목표(072). 목표는 차례 「더보기」에서 바꾼다. 칸을 벗어나면 `ms-goal` 로 저장한다(edit.js). 자료집과 옛 API 에는 없다
    let daily = get(d, "daily")?;
    let goal = if truthy(daily) && !w.shelf {
        let target = get(daily, "target")?;
        let now = if truthy(target) { int_of(target)? } else { String::new() };
        format!(
            r#"<form class="iedit wgoal fields" data-id="{}" data-version="{}" data-op="ms-goal">{}{SAID}</form>"#,
            e(root),
            id_of(at(d, "book")?, "version")?,
            text_row("하루 목표", "daily_target", &now, 7, r#" inputmode="numeric" placeholder="공백 포함 글자 수""#)
        )
    } else {
        String::new()
    };
    let book = s_of(at(at(at(w.levels, root)?, "parent")?, "title")?)?;
    let scene = at(d, "scene")?;
    let (it, role) = if truthy(scene) {
        let it = at(scene, "item")?;
        let props = get(it, "props")?;
        (Some(it), if matches!(props, Value::Dict(_)) { get(props, "role")?.clone() } else { Value::Null })
    } else {
        (None, Value::Null)
    };
    // 그릇(원고, 장, 아래에 글이 든 것)은 카드가 먼저이고 장면은 본문이 먼저다. 원고 자체에는 본문이 없다
    let holds = match cli::get_key(w.levels, chosen)? {
        Some(level) => !items(at(level, "items")?)?.is_empty(),
        None => false,
    };
    let compared = at(d, "compare")?;
    let (snap_list, snapped) = (get(d, "snapshots")?, get(d, "snap")?);
    // 이어 보기(`view=read`): 가운데에 아래 글을 차례대로 잇는다. 읽기뿐이라 패널이 없다
    let read = get(d, "read")?;
    let reading = truthy(read) && !truthy(compared) && !truthy(snapped);
    let as_cards = !truthy(compared)
        && !truthy(snapped)
        && !reading
        && (it.is_none() || view == "cards" || (view.is_empty() && (holds || is(&role, "chapter") || is(&role, "folder"))));
    let mut crumbs = vec![format!(r#"<a href="{}">{}</a>"#, href(root, root, ""), e(book))];
    for id in items(at(d, "path")?)? {
        let id = s_of(id)?;
        let name = match row_of(&w, id)? {
            Some(r) => es(r, "title")?,
            None => e(id),
        };
        crumbs.push(format!(r#"<a href="{}">{name}</a>"#, href(root, id, "")));
    }
    // 장면에서 「카드」를 누르면 그 장면이 든 그릇의 카드 판으로 간다
    let up = match scene {
        s if truthy(s) && !holds => id_of(at(s, "parent")?, "id")?,
        _ => chosen.to_owned(),
    };
    // 나무 전체(`/ms/tree`)를 읽었을 때만 「목록」 보기와 찾아서 고르는 옮기기 창이 있다(064 전의 API 에는 없다)
    let tree = get(d, "tree")?;
    let listing = view == "list" && truthy(tree) && !truthy(compared) && !truthy(snapped);
    let tab = |to: String, word: &str, on: bool| {
        format!(r#"<a href="{to}"{}>{word}</a>"#, if on { r#" class="on" aria-current="page""# } else { "" })
    };
    let seg = if it.is_some() || truthy(tree) {
        format!(
            r#"<div class="seg">{}{}{}{}</div>"#,
            if it.is_some() { tab(href(root, chosen, "text"), "본문", !as_cards && !listing && !reading) } else { String::new() },
            tab(href(root, &up, "cards"), "카드", as_cards && !listing),
            if truthy(tree) { tab(href(root, chosen, "list"), "목록", listing) } else { String::new() },
            // 장면에서 누르면 그 장면이 든 그릇을 이어 본다(카드와 같다). 자료집은 시트뿐이라 없다
            if truthy(tree) && !w.shelf { tab(href(root, &up, "read"), "이어 보기", reading) } else { String::new() }
        )
    } else {
        String::new()
    };
    // 참조 칸은 글의 본문이나 비교를 편 화면에만 있다(쓰면서 옆에 두고 읽는 칸이다). 자료집에는 없다
    let refers = it.is_some() && !as_cards && !listing && !reading && truthy(tree) && !w.shelf;
    let title = it.map_or(Ok(book), |it| s_of(at(it, "title")?))?;
    let mut info = String::new();
    let mid = match it {
        _ if listing => {
            let seek = super::write_list::Seek {
                term: s_of(at(d, "q")?)?,
                found: get(d, "find")?,
                more: truthy(get(d, "more")?),
                exact: get(d, "exact")?,
                find: s_of(at(d, "xfind")?)?,
                with: s_of(at(d, "xwith")?)?,
                case: truthy(get(d, "xcase")?),
            };
            super::write_list::list(&w, tree, types, book, lib, &seek)?
        }
        _ if reading => reader(&w, title, read)?,
        Some(it) if truthy(compared) => compare(&w, it, compared)?,
        Some(it) if truthy(snapped) => snap_compare(&w, it, snapped, snap_list)?,
        // 휴지통의 글은 복원한 뒤에 옮긴다. 아래에 글이 없는 휴지통의 글은 여기서 완전히 지울 수 있다(항목 페이지와 같은 동작 `purge`, 지운 뒤 원고로 돌아간다)
        Some(it) if !as_cards => {
            let mv = if !shut(it)? {
                move_button(chosen, &id_of(at(scene, "parent")?, "id")?, "옮기기")
            } else if holds {
                // 아래에 글이 있는 휴지통의 글: 그 아래 글까지 지운다. 지울 수를 먼저 보이고 제목을 똑같이 입력해야 지운다(edit.js 의 wipe, 동작 `ms-empty`)
                format!(
                    r#"<div class="wipe" data-id="{}" data-kind="note" data-title="{}" data-back="{}"><button type="button" class="bad" data-wipe="ms-empty">완전 삭제</button><div class="ask" hidden></div>{SAID}</div>"#,
                    e(chosen),
                    e(title),
                    href(root, root, "")
                )
            } else {
                format!(
                    r#"<div class="wipe" data-id="{}" data-kind="note" data-back="{}"><button type="button" class="bad" data-wipe="purge">완전 삭제</button><div class="ask" hidden></div>{SAID}</div>"#,
                    e(chosen),
                    href(root, root, "")
                )
            };
            // 좁은 창(1199px 이하)에서 스냅샷 칸을 이 줄 아래로 펼치는 단추. 넓은 창은 오른쪽 패널의 「스냅샷」이 한다
            let mv = if matches!(snap_list, Value::List(_)) {
                format!(
                    r#"{mv}<button type="button" class="wsnapt" aria-expanded="false">스냅샷 <span class="m">{}</span></button>"#,
                    items(snap_list)?.len()
                )
            } else {
                mv
            };
            let mv = if refers { format!(r#"{mv}<button type="button" class="wreft" aria-expanded="false">참조</button>"#) } else { mv };
            let (mid, form) = editor(it, at(scene, "count")?, types, &mv, daily)?;
            info = form;
            mid
        }
        _ => {
            let day = if chosen == root && truthy(daily) { format!(" | {}", day_word(daily)?) } else { String::new() };
            let sum = sum_word(&w, chosen)?.map_or(String::new(), |s| format!(r#"<p class="m wsum">{s}{day}</p>"#));
            format!("<h1>{}</h1>{sum}{}", e(title), cards(&w)?)
        }
    };
    // 오른쪽 패널의 칸: 정보(글을 열었을 때) · 자료(자료가 있을 때) · AI. 목록 보기는 표가 넓어 패널을 두지 않는다(고른 장면이 없는 화면이다)
    let mut sides: Vec<(&str, &str)> = Vec::new();
    if !listing && !reading {
        if !info.is_empty() {
            sides.push(("info", "정보"));
        }
        if truthy(lib) {
            sides.push(("lib", "자료"));
        }
        sides.push(("ai", "AI"));
    }
    // 스냅샷 칸은 글의 본문이나 비교를 편 화면에만 있다
    let snaps_of = match it {
        Some(it) if !listing && !reading && !as_cards && matches!(snap_list, Value::List(_)) => Some(it),
        _ => None,
    };
    if snaps_of.is_some() {
        sides.push(("snap", "스냅샷"));
    }
    if refers {
        sides.push(("ref", "참조"));
    }
    // 위 줄: 차례 단추(좁은 화면) · 지금 위치 · 보기 전환 · 패널 단추(좁은 화면)
    let opens: String = sides
        .iter()
        .filter(|(key, _)| *key != "snap" && *key != "ref")
        .map(|(key, word)| format!(r#"<button type="button" data-wopen="{key}" aria-label="{word} 칸 열기">{word}</button>"#))
        .collect();
    let bar = format!(
        r#"<div class="wbar"><button type="button" data-wopen="bind" aria-label="차례 열기">차례</button><p class="wpath m">{}</p>{seg}{opens}</div>"#,
        crumbs.join(" > ")
    );
    let side = if listing || reading {
        String::new()
    } else {
        let shown = if truthy(compared) { id_of(compared, "id")? } else { String::new() };
        let info_html = if info.is_empty() {
            String::new()
        } else {
            format!(r#"<aside class="winfo" aria-label="정보">{}{info}</aside>"#, side_head("정보", &sides))
        };
        let lib_html = if truthy(lib) { library(&w, lib, get(d, "projects")?, get(d, "sheet")?, &sides)? } else { String::new() };
        let snap_html = match snaps_of {
            Some(it) => {
                let on = match (truthy(snapped), if truthy(snapped) { get(snapped, "picked")? } else { &Value::Null }) {
                    (false, _) => String::new(),
                    (true, Value::Null) => id_of(at(snapped, "from")?, "id")?,
                    (true, v) => str_of(v),
                };
                snaps(&w, it, snap_list, &on, &sides)?
            }
            None => String::new(),
        };
        let ref_html =
            if refers { refer(&w, &href(root, chosen, view), tree, get(d, "refer")?, get(d, "ref_prev")?, &sides)? } else { String::new() };
        info_html
            + &lib_html
            + &ai(&w, scene, at(d, "proposals")?, get(d, "findings")?, (get(d, "assign")?, get(d, "aijobs")?), &shown, &sides)?
            + &snap_html
            + &ref_html
    };
    let body = format!(
        r#"<div class="write{}" data-root="{}">{bar}{}<section class="wmid">{mid}</section>{}{}</div>"#,
        if listing {
            " listing"
        } else if reading {
            " reading"
        } else {
            ""
        },
        e(root),
        binder(&w, book, tree, &goal)?,
        side,
        if truthy(compared) || truthy(snapped) {
            String::new()
        } else if truthy(tree) {
            super::write_list::move_box(&w, tree, book)?
        } else {
            move_box(&w, book)?
        }
    );
    Ok((title.to_owned(), body))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AI 담당 모듈이 빌드에 없거나 꺼지면 화면이 담당 목록을 읽지 않는다(null). 그때 「맡기기」 칸은 빈 칸이 아니라 아예 없다.
    #[test]
    fn run_box_hides_without_agent() {
        assert_eq!(run_box("5", &Value::Null, &Value::Null, (0, 0)).unwrap(), "");
        let off = engram_core::json::loads(r#"[{"module": "manuscript", "engine": "off"}]"#).unwrap();
        assert!(
            run_box("5", &off, &Value::Null, (0, 0)).unwrap().contains(r#"href="/ai""#),
            "모듈은 있는데 담당이 없으면 정하는 곳을 알린다"
        );
        assert_eq!(ai_empty(&off).unwrap(), "아직 없어요");
        assert_eq!(ai_empty(&Value::Null).unwrap(), "아직 없어요");
    }

    /// 끝난 일의 안내: 제안 일은 열린 제안 수를, 검사는 열린 지적 수를 센다.
    #[test]
    fn run_box_counts_what_the_job_made() {
        let seat = engram_core::json::loads(r#"[{"module": "manuscript", "engine": "claude", "model": null, "effort": null}]"#).unwrap();
        let job = |kind: &str| {
            engram_core::json::loads(&format!(r#"[{{"kind": "{kind}", "state": "done", "finished_at": "2026-11-29T08:55:46+09:00"}}]"#))
                .unwrap()
        };
        assert!(run_box("5", &seat, &job("polish"), (2, 0)).unwrap().contains("다듬기가 끝났어요 (08:55). 위 제안 2개를 봐요."));
        assert!(run_box("5", &seat, &job("continue"), (0, 3)).unwrap().contains("이어 쓰기가 끝났어요 (08:55). 바꿀 곳이 없었어요."));
        assert!(run_box("5", &seat, &job("synopsis"), (1, 0)).unwrap().contains("장면 요약이 끝났어요"));
        assert!(run_box("5", &seat, &job("check"), (2, 0)).unwrap().contains("검사가 끝났어요 (08:55). 고칠 곳을 못 찾았어요."));
        assert!(run_box("5", &seat, &job("polish"), (0, 0)).unwrap().contains(r#"<option value="polish" selected>"#));
        assert_eq!(ai_empty(&seat).unwrap(), "'맡기기'를 누르면 여기에 생겨요");
    }

    /// 카드 번호는 보이는 카드의 차례다. 휴지통에 든 글이 저장된 차례 1번을 쥐고 있어도 다음 글이 1번이다.
    #[test]
    fn cards_number_skips_trashed() {
        let levels = engram_core::json::loads(
            r#"{"9": {"items": [
                {"id": 11, "pos": 1, "status": "cancelled", "role": "chapter", "title": "1장.", "kids": 0, "target": null, "label": null, "synopsis": null, "scene_status": null, "chars_sp": null, "target_chars": null, "episode_no": null},
                {"id": 12, "pos": 2, "status": "active", "role": "episode", "title": "1화", "words": 3, "kids": 0, "target": null, "label": null, "synopsis": null, "scene_status": null, "chars_sp": null, "target_chars": null, "episode_no": null},
                {"id": 13, "pos": 3, "status": "active", "role": "episode", "title": "2화", "words": 3, "kids": 0, "target": null, "label": null, "synopsis": null, "scene_status": null, "chars_sp": null, "target_chars": null, "episode_no": null}]}}"#,
        )
        .unwrap();
        let w = W { root: "9", at: "9", levels: &levels, colors: &Value::Null, totals: &Value::Null, shelf: false };
        let html = cards(&w).unwrap();
        assert!(!html.contains(r#"data-ms="11""#), "휴지통 글은 카드가 없다");
        assert!(html.contains(r#"data-ms="12" data-label=""#) && html.contains(r#"<span class="n">1</span>"#), "{html}");
        assert!(html.contains(r#"<span class="n">2</span>"#) && !html.contains(r#"<span class="n">3</span>"#), "{html}");
    }

    /// 고르는 일은 화면 동작(aijob 의 job 칸)이 받는 것과 같다.
    #[cfg(feature = "agent")]
    #[test]
    fn run_jobs_match_the_edit_op() {
        let mut ours: Vec<&str> = RUN_JOBS.iter().map(|j| j.key).collect();
        let mut theirs = crate::edits::AI_JOB_KINDS.to_vec();
        ours.sort_unstable();
        theirs.sort_unstable();
        assert_eq!(ours, theirs);
    }
}
