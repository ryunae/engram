//! 모듈 작업판(`work`)의 화면 그리기: 개발 화면(/dev)의 저장소 고르기와 보드 뼈대.
//! 보드의 막대와 세 보기는 `assets/work/devboard.js` 가 그린다. 길은 `screen/work.rs`.
//! 개발 전체를 보는 화면이다. 보기만 하고 고치지 않는다. 못 읽은 칸은 그 칸만 비운다.

use super::*;

/// `{n:,}`.
fn commas(v: &Value) -> R<String> {
    let n = num(v)?.to_string();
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

/// git 줄: 「커밋 N · 구조 문서 뒤 n커밋 · 문서 검사 통과」. 걸린 문서 검사는 마우스를 올리면 보인다.
fn git_line(g: &Value) -> R<String> {
    if !truthy(g) {
        return Ok(String::new());
    }
    let mut left = if truthy(at(g, "total")?) { format!("커밋 {}", commas(at(g, "total")?)?) } else { "커밋 없음".to_owned() };
    match crate::v::get(g, "docs_behind")? {
        Value::Null => {}
        n if !truthy(n) => left += " | 구조 문서 최신",
        n => left += &format!(" | 구조 문서 뒤 {}커밋", commas(n)?),
    }
    let why = match crate::v::get(g, "docs_check")? {
        Value::List(found) if found.is_empty() => {
            left += " | 문서 검사 통과";
            String::new()
        }
        Value::List(found) => {
            left += &format!(" | 문서 검사 {}건", found.len());
            format!(r#" title="{}""#, e(&found.iter().map(str_of).collect::<Vec<_>>().join("\n")))
        }
        _ => String::new(),
    };
    Ok(format!(r#"<span class="dbgit"{why}>{}</span>"#, e(&left)))
}

/// 마지막 변경 글자: 작업일지 시각이면 「11/16 17:29」, 커밋 날만 있으면 「11/16」.
fn when(last: &Value) -> R<String> {
    let Value::Str(t) = last else { return Ok(String::new()) };
    let day = t.get(5..10).unwrap_or("").replace('-', "/");
    let day = day.strip_prefix('0').unwrap_or(&day).to_owned();
    Ok(match t.get(11..16) {
        Some(hm) => format!("{day} {hm}"),
        None => day,
    })
}

/// 개발 화면(/dev): 저장소 고르기. 카드를 누르면 그 저장소의 보드로 간다.
pub fn dev_picker_page(cards: &[Value]) -> R<String> {
    let mut html = String::new();
    for c in cards {
        let (open, attn) = (num(at(c, "open")?)?, num(at(c, "attn")?)?);
        let work = if open == 0 && attn == 0 {
            String::new()
        } else {
            // 확인할 일은 있을 때만 적는다
            let ask = if attn > 0 { format!(" | 확인할 일 {attn}") } else { String::new() };
            format!(r#"<span{}>남은 일 {open}{ask}</span>"#, if attn > 0 { r#" class="attn""# } else { "" })
        };
        let foot =
            [when(at(c, "last")?)?, if truthy(at(c, "total")?) { format!("커밋 {}", commas(at(c, "total")?)?) } else { String::new() }]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(" | ");
        html += &format!(
            r#"<a class="dbcard" href="/dev?repo={}"><b>{}</b>{work}<small>{}</small></a>"#,
            crate::v::quote(s_of(at(c, "repo")?)?, ""),
            es(c, "name")?,
            e(&foot)
        );
    }
    if html.is_empty() {
        html = r#"<p class="m">저장소가 없어요</p>"#.to_owned();
    }
    Ok(format!(r#"<h1>개발</h1><p class="m">최근 변경순</p><div class="dbcards">{html}</div>"#))
}

/// 개발 보드의 뼈대. 머리(고르기 화면으로 돌아가기, 저장소 이름과 git 줄, 다른 저장소 확인 대기)만 여기서 그리고,
/// 막대와 세 보기는 assets/work/devboard.js 가 `dbdata` 로 그린다.
pub fn dev_board_page(d: &Value) -> R<String> {
    let here = s_of(at(d, "repo")?)?;
    let away = items(at(d, "check_elsewhere")?)?;
    let check = if away.is_empty() {
        String::new()
    } else {
        let total: i128 = away.iter().map(|x| num(at(x, "n")?)).sum::<R<i128>>()?;
        let links = away
            .iter()
            .map(|x| {
                let r = s_of(at(x, "repo")?)?;
                Ok(format!(
                    r#"<a href="/dev?repo={}">{} {}</a>"#,
                    crate::v::quote(r, ""),
                    e(r.rsplit('/').next().unwrap_or(r)),
                    str_of(at(x, "n")?)
                ))
            })
            .collect::<R<Vec<_>>>()?
            .join(", ");
        format!(r#"<p class="dbcheck">다른 저장소에서 확인 대기 {total} | {links}</p>"#)
    };
    let blob = json::dumps(d, false, false).replace('<', "\\u003c");
    let back = icon("chevron-left");
    Ok(format!(
        r#"<a class="dbback" href="/dev">{back}저장소</a><div class="dbtop"><h1>{}</h1>{}</div>{check}<div id="db"></div><script type="application/json" id="dbdata">{blob}</script>"#,
        e(here.rsplit('/').next().unwrap_or(here)),
        git_line(at(d, "git")?)?
    ))
}
