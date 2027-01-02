//! 부품 그리는 함수. 모양은 `assets/ui.css` 의 같은 이름 칸에 있다.

use crate::ICON_SPRITE;

/// HTML 이스케이프.
pub fn e(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            c => out.push(c),
        }
    }
    out
}

/// 아이콘. `name` 은 Lucide 이름이고 그 화면의 [`sprite`] 에 들어 있어야 보인다.
pub fn icon(name: &str) -> String {
    format!(r##"<svg class="i" aria-hidden="true"><use href="#i-{name}"/></svg>"##)
}

/// 화면이 쓰는 아이콘만 모은 그림. `<body>` 바로 뒤에 한 번 둔다. 없는 이름이면 멈춘다(모듈을 띄울 때나 시험에서 바로 드러난다).
pub fn sprite(names: &[&str]) -> String {
    let symbols: String = names
        .iter()
        .map(|name| {
            let id = format!(r#"<symbol id="i-{name}" "#);
            let from = ICON_SPRITE.find(&id).unwrap_or_else(|| panic!("icons.svg 에 없는 아이콘: {name}"));
            let end = ICON_SPRITE[from..].find("</symbol>").map_or(ICON_SPRITE.len(), |n| from + n + "</symbol>".len());
            &ICON_SPRITE[from..end]
        })
        .collect();
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" class="sprite" width="0" height="0" aria-hidden="true">{symbols}</svg>"#)
}

/// 모듈의 맨 위 줄: 제목과, 오른쪽 끝에 엔그램으로 돌아가는 링크(`engram` 주소가 있을 때만).
pub fn head(title: &str, engram: Option<&str>) -> String {
    let home = engram.map_or(String::new(), |u| format!(r#"<a class="home" href="{}">Engram{}</a>"#, e(u), icon("external-link")));
    format!(r#"<header class="head"><h1>{}</h1>{home}</header>"#, e(title))
}

/// 되돌아가기 한 줄. 제목 위에 둔다.
pub fn back(href: &str, name: &str) -> String {
    format!(r#"<div class="crumb" role="navigation" aria-label="위치"><a href="{}">{}{}</a></div>"#, e(href), icon("chevron-left"), e(name))
}

/// 탭 줄. 칸은 (주소, 이름, 수)이고 수가 0 이면 적지 않는다. `here` 와 같은 주소가 지금 탭이다.
/// 탭이 많아 폰에서 한 줄에 다 보여야 하면 [`tabs_even`].
pub fn tabs(label: &str, here: &str, items: &[(&str, &str, usize)]) -> String {
    tab_row("seg kinds", label, here, items)
}

/// 폰에서 폭을 나눠 한 줄에 다 보이는 탭 줄.
pub fn tabs_even(label: &str, here: &str, items: &[(&str, &str, usize)]) -> String {
    tab_row("seg kinds even", label, here, items)
}

fn tab_row(class: &str, label: &str, here: &str, items: &[(&str, &str, usize)]) -> String {
    let links: String = items
        .iter()
        .map(|(href, name, n)| {
            let count = if *n > 0 { format!(r#" <span class="c">{n}</span>"#) } else { String::new() };
            let on = if *href == here { r#" class="on" aria-current="page""# } else { "" };
            format!(r#"<a href="{}"{on}>{}{count}</a>"#, e(href), e(name))
        })
        .collect();
    format!(r#"<div class="{class}" role="navigation" aria-label="{}">{links}</div>"#, e(label))
}

/// 상태 점의 색. 색 하나로만 알리지 않게 늘 옆에 글을 둔다.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Plain,
    Ok,
    Warn,
    Stop,
}

/// 이름 옆 작은 상태 점.
pub fn dot(tone: Tone) -> &'static str {
    match tone {
        Tone::Plain => r#"<i class="sdot"></i>"#,
        Tone::Ok => r#"<i class="sdot ok"></i>"#,
        Tone::Warn => r#"<i class="sdot warn"></i>"#,
        Tone::Stop => r#"<i class="sdot stop"></i>"#,
    }
}

/// 딱지. 예외에만 붙인다(완료나 정상에는 달지 않는다). `Plain`·`Ok` 는 흐린 회색, `Warn` 은 주의색 바탕, `Stop` 은 위험색 바탕.
pub fn badge(tone: Tone, text: &str) -> String {
    let class = match tone {
        Tone::Plain | Tone::Ok => "state",
        Tone::Warn => "state decision",
        Tone::Stop => "badge hot",
    };
    format!(r#"<span class="{class}">{}</span>"#, e(text))
}

/// 하나 고르기(라디오 묶음). 칸은 (값, 이름, 앞의 점)이고 `on` 과 같은 값이 골라져 있다.
pub fn pick_one(name: &str, label: &str, on: &str, items: &[(&str, &str, Option<Tone>)]) -> String {
    let cells: String = items
        .iter()
        .map(|(value, text, tone)| {
            format!(
                r#"<label><input type="radio" name="{}" value="{}"{}>{}{}</label>"#,
                e(name),
                e(value),
                if *value == on { " checked" } else { "" },
                tone.map_or("", dot),
                e(text)
            )
        })
        .collect();
    format!(r#"<div class="seg" role="radiogroup" aria-label="{}">{cells}</div>"#, e(label))
}

/// 이름과 입력 칸 한 쌍. `input` 은 이미 그린 `<input>`, `<select>`, `<textarea>` 다. 모양은 바깥의 `class="fields"`(양식이면 `fields stack`)가 준다.
pub fn field(name: &str, input: &str) -> String {
    format!(r#"<label class="fd">{}{input}</label>"#, e(name))
}

/// 체크 칸 한 줄.
pub fn check(name: &str, value: &str, text: &str, on: bool) -> String {
    format!(
        r#"<label class="ckl"><input type="checkbox" name="{}" value="{}"{}>{}</label>"#,
        e(name),
        e(value),
        if on { " checked" } else { "" },
        e(text)
    )
}

/// 고르기 칸의 한 줄. `attrs` 는 앞에 빈칸을 둔 속성 조각이다.
pub fn option(value: &str, text: &str, on: bool, attrs: &str) -> String {
    format!(r#"<option value="{}"{}{attrs}>{}</option>"#, e(value), if on { " selected" } else { "" }, e(text))
}

/// 구역: 제목(뒤에 수, 0 이면 적지 않음)과 그 아래 선, 내용. `body` 는 이미 그린 조각이다.
pub fn section(title: &str, count: usize, body: &str) -> String {
    let n = if count > 0 { format!(r#"<span class="c">{count}</span>"#) } else { String::new() };
    format!(r#"<section class="card"><h2>{}{n}</h2>{body}</section>"#, e(title))
}

/// 누르면 한 건으로 가는 줄. 줄 전체가 링크이고 오른쪽 끝에 화살표가 선다. `tags` 는 이름 뒤의 딱지(이미 그린 조각), `note` 는 아래 흐린 한 줄(비면 안 그림).
pub fn row(href: &str, name: &str, tags: &str, note: &str) -> String {
    let small = if note.is_empty() { String::new() } else { format!("<small>{}</small>", e(note)) };
    let gap = if tags.is_empty() { "" } else { " " };
    format!(
        r#"<li><a class="lr" href="{}"><span class="lt">{}{gap}{tags}</span>{small}{}</a></li>"#,
        e(href),
        e(name),
        icon("chevron-right")
    )
}

/// [`row`] 를 담는 목록. `rows` 는 이미 그린 줄들이다.
pub fn rows(rows: &str) -> String {
    format!(r#"<ul class="lrows">{rows}</ul>"#)
}

/// 단추 줄. `acts` 는 이미 그린 `<button>` 과 [`link_button`] 이고 주 단추를 앞에 둔다.
pub fn buttons(acts: &str) -> String {
    format!(r#"<div class="btnrow">{acts}</div>"#)
}

/// 단추 모양 링크. `main` 이면 주 단추 색.
pub fn link_button(href: &str, text: &str, main: bool) -> String {
    format!(r#"<a class="btn{}" href="{}">{}</a>"#, if main { " pri" } else { "" }, e(href), e(text))
}

/// 알림 한 줄. `Plain`·`Ok` 는 회색, `Warn` 은 주의색, `Stop` 은 위험색 바탕. `text` 는 이미 그린 조각이다(링크를 넣을 수 있다. 글만이면 [`e`] 로 감싼다).
pub fn said(tone: Tone, text: &str) -> String {
    let more = match tone {
        Tone::Plain | Tone::Ok => " note",
        Tone::Warn => "",
        Tone::Stop => " stop",
    };
    format!(r#"<p class="said{more}" role="status">{text}</p>"#)
}

/// 빈 자리의 글 한 줄.
pub fn empty(text: &str) -> String {
    format!(r#"<p class="m">{}</p>"#, e(text))
}

/// 불러오지 못한 자리. 빈 자리와 달리 눈에 띄게 그리고 「다시 시도」(지금 주소를 다시 여는 링크)를 둔다. `what` 은 이미 그린 조각이다.
pub fn unread(what: &str) -> String {
    format!(r#"<p class="unread" role="status">{what} <a href="">다시 시도</a></p>"#)
}

/// 전체 가운데 얼마인지 보이는 가로 막대. 화면 정책이 인라인 style 을 막아 길이는 SVG 속성으로 넣는다.
/// 숫자는 늘 옆 글자에 있어 막대는 읽어 주지 않는다. 0 이 아니면 한 칸은 보이게 한다.
pub fn bar(n: impl Into<i128>, of: impl Into<i128>) -> String {
    let (n, of) = (n.into(), of.into());
    let pct = if n <= 0 || of <= 0 { 0 } else { (n * 100 / of).clamp(1, 100) };
    format!(
        r#"<svg class="gauge" viewBox="0 0 100 4" preserveAspectRatio="none" aria-hidden="true"><rect class="t" width="100" height="4"/><rect width="{pct}" height="4"/></svg>"#
    )
}

/// 숫자 칸 묶음: 칸마다 이름, 큰 숫자, 아래 한 줄. 칸 사이는 점선이다. 값과 아래 줄은 이미 그린 조각이다.
pub fn stats(cells: &[(&str, String, String)]) -> String {
    let inner: String = cells.iter().map(|(name, value, note)| format!(r#"<div><small>{}</small>{value}{note}</div>"#, e(name))).collect();
    format!(r#"<div class="stats">{inner}</div>"#)
}

/// 줄 아래 펼치는 칸: 굵은 이름과 닫기 단추가 있는 머리, 그 아래 `body`(이미 그린 조각). 처음에는 숨겨 둔다.
/// 여닫기는 화면 쪽 스크립트가 `hidden` 으로 한다.
pub fn panel(cls: &str, name: &str, attrs: &str, body: &str) -> String {
    format!(
        r#"<section class="panel {cls}"{attrs} hidden aria-label="{0}"><div class="phead"><b>{0}</b><button type="button" class="px" aria-label="닫기" title="닫기">{1}</button></div>{body}</section>"#,
        e(name),
        icon("x")
    )
}

/// 요약 한 줄: 이름과 숫자 몇 쌍, 그 줄 끝에 주 단추 하나(`act`, 이미 그린 조각, 없으면 빈 글).
/// 숫자는 이미 그린 조각이다. 폰에서는 단추가 아래 줄 전체 폭으로 내려간다.
pub fn sumline(cells: &[(&str, String)], act: &str) -> String {
    let dl: String = cells.iter().map(|(name, value)| format!("<div><dt>{}</dt><dd>{value}</dd></div>", e(name))).collect();
    format!(r#"<div class="sumline"><dl>{dl}</dl>{act}</div>"#)
}

/// 접는 묶음: 머리(굵은 이름, 회색 한 줄, 오른쪽 값)를 누르면 안의 줄(`body`)이 펼쳐진다.
/// 선은 바깥일수록 진하다: 구역 제목 선(`--line-head`) > 묶음 테두리(`--line-1`) > 안 줄 사이(`--line-3`).
/// `meta`·`side`·`body` 는 이미 그린 조각, `attrs` 는 앞에 빈칸을 둔 속성 조각이다.
pub fn grp(name: &str, meta: &str, side: &str, body: &str, open: bool, attrs: &str) -> String {
    format!(
        r#"<details class="grp"{attrs}{}><summary><span class="gw"><b>{}</b><small>{meta}</small></span><span class="gs">{side}</span></summary><div class="gb">{body}</div></details>"#,
        if open { " open" } else { "" },
        e(name)
    )
}

/// 목록 안 묶음 머리: 굵은 이름, 회색 한 줄, 오른쪽 값. 접지 않는 묶음(날짜별 목록 등)의 머리다. `meta`·`side` 는 이미 그린 조각이다.
pub fn ghead(name: &str, meta: &str, side: &str) -> String {
    format!(r#"<div class="ghead"><span class="gw"><b>{}</b><small>{meta}</small></span><span class="gs">{side}</span></div>"#, e(name))
}

/// 줄 아래 고치기: 한 줄 요약(날짜, 굵은 이름과 회색 한 줄, 오른쪽 금액)을 누르면 그 줄 바로 아래에 `body` 가 펼쳐진다.
/// 묶음([`grp`]) 안에 쌓아 쓴다. `meta`·`amount`·`body` 는 이미 그린 조각, `attrs` 는 앞에 빈칸을 둔 속성 조각이다.
pub fn rowfix(day: &str, name: &str, meta: &str, amount: &str, body: &str, attrs: &str) -> String {
    format!(
        r#"<details class="rowfix"{attrs}><summary><span class="rd">{}</span><span class="rw"><b>{}</b><small>{meta}</small></span><span class="ra">{amount}</span></summary><div class="rb">{body}</div></details>"#,
        e(day),
        e(name)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_escaped() {
        let bad = r#"<b>"'&"#;
        let safe = "&lt;b&gt;&quot;&#x27;&amp;";
        for html in [
            head(bad, Some("https://e.example/?a=1&b=2")),
            back("/", bad),
            tabs(bad, "/", &[("/", bad, 1)]),
            pick_one("h", bad, "a", &[("a", bad, Some(Tone::Warn))]),
            field(bad, "<input>"),
            check("c", "1", bad, true),
            section(bad, 2, ""),
            row("/p/1", bad, "", bad),
            link_button("/", bad, true),
            said(Tone::Warn, &e(bad)),
            empty(bad),
            badge(Tone::Stop, bad),
        ] {
            assert!(html.contains(safe) && !html.contains("<b>\""), "{html}");
        }
        assert!(head("x", Some("https://e.example/?a=1&b=2")).contains("?a=1&amp;b=2"));
    }

    /// 고른 아이콘만, 적은 차례로 담는다.
    #[test]
    fn sprite_picks() {
        let s = sprite(&["chevron-right", "external-link"]);
        assert_eq!(s.matches("<symbol ").count(), 2, "{s}");
        assert!(s.find("i-chevron-right").unwrap() < s.find("i-external-link").unwrap() && s.ends_with("</symbol></svg>"));
    }

    #[test]
    #[should_panic(expected = "없는 아이콘")]
    fn sprite_stops_on_unknown_names() {
        sprite(&["no-such-icon"]);
    }

    /// 부품이 부르는 아이콘은 모두 icons.svg 에 있다.
    #[test]
    fn parts_use_known_icons() {
        let used = [head("x", Some("/")), back("/", "x"), row("/", "x", "", ""), panel("", "x", "", "")].concat();
        for name in used.split("#i-").skip(1).filter_map(|s| s.split('"').next()) {
            sprite(&[name]);
        }
    }

    /// 수가 0 이거나 글이 비면 그 자리를 만들지 않는다.
    #[test]
    fn nothing_to_say_draws_nothing() {
        assert!(!tabs("메뉴", "/", &[("/", "하나", 0)]).contains(r#"class="c""#));
        assert!(!section("제목", 0, "").contains(r#"class="c""#));
        assert!(!row("/", "이름", "", "").contains("<small>"));
        assert!(!head("제목", None).contains("<a"));
    }
}
