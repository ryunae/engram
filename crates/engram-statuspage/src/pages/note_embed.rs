//! 노트 본문에 끼운 다른 노트(`![[노트 이름]]`, 2026-12-15). 한 문단이 통째로 `![[이름]]` 일 때만 그 자리에 그 노트를 읽기 전용 상자로 보인다.
//! mdhtml 은 `![[…]]` 를 글자 그대로 낸다. 노트 화면이 그린 본문에서 그 문단을 찾아 여기서 상자로 바꾼다(틀 표 박기 `type_embed` 와 같은 방식).
//! 그래서 이 채우기를 부르지 않는 곳(공유 사본, 링크 미리보기, 편집기 미리보기, 달력, 원고 묶기)은 지금처럼 글자 그대로다. 다른 노트 글이 공유 사본으로 나가지 않는다.
//! 인용(`>`)이나 상자 안이어도 문단 하나가 통째로 `![[이름]]` 이면 편다. 목록 항목, 글 중간, 코드 안은 글자다.
//! 한 단계만 편다(끼운 노트 안의 `![[…]]` 는 글자). 자기 자신, 못 찾은 이름, 둘 이상 걸리는 이름, 노트가 아닌 것은 글자 그대로 둔다(옛 `![[그림.png]]` 도).
//! 연결(백링크)에는 세지 않는다. DB 는 `![[…]]` 를 연결로 보지 않는다(`core.body_refs`).

use engram_core::json::Value;
use engram_core::py::urlencode;

use super::wiki_targets;
use crate::mdhtml;
use crate::v::{R, at, e, es, get, id_of, is, items, num, s_of, str_of};

/// 한 화면에서 펴는 자리 수. 자리마다 읽기가 세 번(이름 찾기, 항목, 연결)이다. 넘는 자리는 이름 링크만 보인다.
// ponytail: 자리를 차례로 읽는다(많아야 15번, 로컬 API). 느려지면 fetch_concurrently 로 한꺼번에 읽는다
const SLOTS_MAX: usize = 5;

/// `v::e` 를 되돌린다. 자리 안의 글은 `e` 로만 나온다.
fn plain(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#x27;", "'").replace("&amp;", "&")
}

/// `html[at..]` 가 `![[이름]]</p>` 로 시작하고 그 앞이 문단 여는 태그(`<p>`, 고칠 수 있는 본문은 `<p data-l="줄">`)면
/// (여는 태그 시작, 여는 태그의 속성, 이름, 닫는 태그 끝). 이름에 `#`(절)이나 `|`(별칭)가 있으면 아니다(다음 단계).
fn slot(html: &str, at: usize) -> Option<(usize, &str, String, usize)> {
    let open = html[..at].rfind('<')?;
    let tag = &html[open..at];
    let attrs = tag.strip_prefix("<p")?.strip_suffix('>')?;
    let line = attrs.strip_prefix(" data-l=\"").and_then(|a| a.strip_suffix('"'));
    if !(attrs.is_empty() || line.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))) {
        return None;
    }
    let rest = &html[at..];
    let shut = rest.find('<')?;
    let name = rest[..shut].strip_prefix("![[")?.strip_suffix("]]")?;
    if !rest[shut..].starts_with("</p>") || name.trim().is_empty() || name.contains(['[', ']', '#', '|', '\n']) {
        return None;
    }
    Some((open, attrs, plain(name.trim()), at + shut + "</p>".len()))
}

/// 끼운 노트 상자. 제목(누르면 원본)과 본문 첫 쪽을 읽기 모양으로 그린다(할 일 상자를 누를 수 없다). 본문 첫 줄의 `# 제목` 은 뺀다.
/// 쪽이 더 있으면 「이어서 읽기」. 지운 노트는 안내만 낸다.
fn embed_html(it: &Value, links: &Value, attrs: &str) -> R<String> {
    if is(at(it, "status")?, "cancelled") {
        return Ok(format!(r#"<div class="emb"{attrs}><p class="m">지운 항목이에요</p></div>"#));
    }
    let id = id_of(it, "id")?;
    let title = s_of(at(it, "title")?)?;
    let raw = match get(it, "body")? {
        Value::Str(s) => s.as_str(),
        _ => "",
    };
    let text = mdhtml::without_title_line(raw, title);
    let parts = get(it, "body_parts")?;
    let more = matches!(parts, Value::Int(_)) && num(parts)? > 1;
    let body = if text.trim().is_empty() {
        r#"<p class="m">본문이 없어요</p>"#.to_owned()
    } else {
        format!(r#"<div class="md">{}</div>"#, mdhtml::render(&text, Some(&wiki_targets(links)?), false, false, ""))
    };
    Ok(format!(
        r#"<div class="emb"{attrs}><p class="embh"><a href="/item/{id}">{}</a></p>{body}{}</div>"#,
        es(it, "title")?,
        if more { format!(r#"<p class="m"><a href="/item/{id}">이어서 읽기</a></p>"#) } else { String::new() }
    ))
}

/// 그린 노트 본문의 `![[이름]]` 문단을 그 노트 상자로 바꾼다. `me` 는 이 노트의 id, `read` 는 API 읽기(`/names`, `/item`, `/links`)이고
/// 못 읽으면 `Null` 을 준다(그 자리는 글자 그대로 두고 화면은 뜬다). 이름 찾기는 `[[이름]]` 을 누를 때와 같다(`/names` exact).
pub fn fill_note_embeds(html: &str, me: &str, mut read: impl FnMut(&str) -> R<Value>) -> R<String> {
    let (mut out, mut from, mut filled) = (String::with_capacity(html.len()), 0, 0);
    let mut look = 0;
    while let Some(n) = html[look..].find(">![[") {
        let at = look + n + 1;
        look = at;
        let Some((open, attrs, name, end)) = slot(html, at) else { continue };
        let drawn = if filled == SLOTS_MAX {
            Some(format!(r#"<p{attrs}><a href="/open?{}">{}</a></p>"#, e(&urlencode(&[("name", name.as_str())])), e(&name)))
        } else {
            let found = read(&format!("/names?{}", urlencode(&[("q", name.as_str()), ("exact", "1"), ("limit", "5")])))?;
            match items(&found).unwrap_or(&[]) {
                [one] if is(at_or_null(one, "kind"), "note") && str_of(at_or_null(one, "id")) != me => {
                    let id = str_of(at_or_null(one, "id"));
                    let (it, links) = (read(&format!("/item?id={id}"))?, read(&format!("/links?id={id}"))?);
                    if matches!(it, Value::Null) || matches!(links, Value::Null) { None } else { Some(embed_html(&it, &links, attrs)?) }
                }
                _ => None,
            }
        };
        if let Some(drawn) = drawn {
            filled += (filled < SLOTS_MAX) as usize;
            out += &html[from..open];
            out += &drawn;
            from = end;
            look = end;
        }
    }
    Ok(out + &html[from..])
}

fn at_or_null<'a>(v: &'a Value, k: &str) -> &'a Value {
    get(v, k).unwrap_or(&Value::Null)
}

#[cfg(test)]
mod tests {
    use engram_core::json;

    use super::*;

    fn links() -> Value {
        json::loads(r#"{"out": [], "in": []}"#).unwrap()
    }

    fn note(id: i64, title: &str, body: &str, more: &str) -> Value {
        let body = json::dumps(&Value::str(body), false, false);
        json::loads(&format!(
            r#"{{"id": {id}, "kind": "note", "status": "active", "title": "{title}", "body": {body}, "body_parts": 1{more}}}"#
        ))
        .unwrap()
    }

    /// 이름마다 `/names` 가 주는 줄과 항목. 읽은 경로를 `seen` 에 적는다.
    fn fill(text: &str, live: bool, seen: &mut Vec<String>) -> String {
        let html = if live { mdhtml::render_live_doc(text, None).0 } else { mdhtml::render(text, None, false, false, "") };
        fill_note_embeds(&html, "1", |p| {
            seen.push(p.to_owned());
            let names = |rows: &str| Ok(json::loads(rows).unwrap());
            Ok(match p {
                p if p.starts_with("/names?q=%EB%82%98&") => return names(r#"[{"id": 2, "kind": "note", "title": "나"}]"#),
                p if p.starts_with("/names?q=%EC%9E%90%EA%B8%B0&") => return names(r#"[{"id": 1, "kind": "note", "title": "자기"}]"#),
                p if p.starts_with("/names?q=%EB%91%98&") => {
                    return names(r#"[{"id": 2, "kind": "note", "title": "둘"}, {"id": 3, "kind": "note", "title": "둘"}]"#);
                }
                p if p.starts_with("/names?q=%EC%9D%BC&") => return names(r#"[{"id": 4, "kind": "task", "title": "일"}]"#),
                p if p.starts_with("/names?q=%EC%A7%80%EC%9A%B4&") => return names(r#"[{"id": 5, "kind": "note", "title": "지운"}]"#),
                p if p.starts_with("/names?q=%EA%B8%B4&") => return names(r#"[{"id": 6, "kind": "note", "title": "긴"}]"#),
                p if p.starts_with("/names?") => return names("[]"),
                "/item?id=2" => note(2, "나", "# 나\n\n끼운 <글>\n\n- [ ] 할 일\n\n![[다]]", ""),
                "/item?id=5" => note(5, "지운", "숨길 글", r#", "status": "cancelled""#),
                "/item?id=6" => {
                    let Value::Dict(mut d) = note(6, "긴", "첫 쪽", "") else { unreachable!() };
                    d.insert("body_parts".to_owned(), Value::int(3));
                    Value::Dict(d)
                }
                p if p.starts_with("/links?id=") => links(),
                _ => Value::Null,
            })
        })
        .unwrap()
    }

    #[test]
    fn embeds_only_a_whole_paragraph_and_only_one_level() {
        let mut seen = Vec::new();
        let html = fill("앞 글\n\n![[나]]\n\n뒤 글", false, &mut seen);
        assert_eq!(
            html,
            "<p>앞 글</p><div class=\"emb\"><p class=\"embh\"><a href=\"/item/2\">나</a></p><div class=\"md\"><p>끼운 &lt;글&gt;</p>\
             <ul><li class=\"task\"><input type=\"checkbox\" disabled> 할 일</li></ul><p>![[다]]</p></div></div><p>뒤 글</p>",
            "끼운 본문은 읽기 모양이고(할 일 상자를 못 누른다) 그 안의 ![[다]] 는 펴지 않는다"
        );
        assert_eq!(seen, ["/names?q=%EB%82%98&exact=1&limit=5", "/item?id=2", "/links?id=2"], "안쪽 자리는 읽지도 않는다");
        // 고칠 수 있는 본문은 문단에 줄 번호가 붙는다. 상자가 그 번호를 이어받는다
        let live = fill("앞\n\n![[나]]", true, &mut Vec::new());
        assert!(live.contains(r#"<div class="emb" data-l="2"><p class="embh">"#), "{live}");
    }

    #[test]
    fn everything_else_stays_as_text() {
        for text in [
            "글 중간의 ![[나]] 는 글자",
            "![[나]] 뒤에 글",
            "앞줄\n![[나]]",
            "- ![[나]]",
            "```\n![[나]]\n```",
            "`![[나]]`",
            "![[나#절]]",
            "![[나|별칭]]",
            "![[없는 이름]]",
            "![[그림.png]]",
            "![[자기]]",
            "![[둘]]",
            "![[일]]",
        ] {
            let plain = mdhtml::render(text, None, false, false, "");
            assert_eq!(fill(text, false, &mut Vec::new()), plain, "{text}");
        }
    }

    #[test]
    fn deleted_long_and_too_many() {
        assert_eq!(fill("![[지운]]", false, &mut Vec::new()), r#"<div class="emb"><p class="m">지운 항목이에요</p></div>"#);
        let long = fill("![[긴]]", false, &mut Vec::new());
        assert!(long.ends_with(r#"<p>첫 쪽</p></div><p class="m"><a href="/item/6">이어서 읽기</a></p></div>"#), "{long}");
        // 여섯째 자리부터는 이름 링크만 보이고 읽지 않는다
        let mut seen = Vec::new();
        let many = fill(&["![[나]]"; 7].join("\n\n"), false, &mut seen);
        assert_eq!(many.matches(r#"<div class="emb">"#).count(), 5);
        assert_eq!(many.matches(r#"<p><a href="/open?name=%EB%82%98">나</a></p>"#).count(), 2, "{many}");
        assert_eq!(seen.len(), 15);
    }

    #[test]
    fn unreadable_slot_stays_as_text() {
        let html = "<p>![[나]]</p>";
        let out = fill_note_embeds(html, "1", |_| Ok(Value::Null)).unwrap();
        assert_eq!(out, html);
    }
}
