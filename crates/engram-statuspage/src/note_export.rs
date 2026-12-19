//! 노트 한 장을 파일로 받기(`/item/<노트 id>/export?format=…`). 본문을 API 에서 읽어 `engram-compile` 에 넘기고 파일을 돌려준다. 읽기뿐이다.
//!
//! - `format`: `docx`, `pdf`, `epub`, `hwpx`, `txt` 는 원고 받기(`compile.rs`)와 같은 묶기다. `md` 는 본문 원문 그대로다.
//! - 묶는 파일에서는 한 줄이 통째로 `![[노트 이름]]` 이면 그 노트의 제목과 본문을 그 자리에 편다(한 단계만, `EMBEDS_MAX` 자리까지).
//!   이름 찾기는 화면(`pages/note_embed.rs`)과 같다. 못 찾은 이름, 둘 이상 걸리는 이름, 자기 자신, 지운 노트는 글자 그대로 둔다.
//! - 본문의 그림(`![설명](/img/번호)`)은 「[그림: 설명]」 한 마디로 바꾼다.
//!
//! 주인 화면(맥 안, 고칠 수 있는 기기)에서만 연다. 그 검사는 부르는 쪽(`http.rs`)이 한다.
//! 원고 받기와 같이 쓰는 것(`File`, `Got`, `file_name`, `whole`)도 여기 둔다. 원고 모듈을 뺀 빌드에서도 노트는 받는다.

use engram_cli::Status;
use engram_compile::{Book, Format, Part, compile};
use engram_core::py::urlencode;

use crate::mdhtml::without_title_line;
use crate::screen::Get;
use crate::v::*;

/// 한 파일에서 펴는 끼운 노트 수. 넘는 자리는 글자 그대로다.
// ponytail: 줄 하나가 통째로 `![[이름]]` 인지만 본다(인용 안, 문단 경계는 안 본다). 화면과 어긋나면 mdhtml 의 문단 나누기를 쓴다
const EMBEDS_MAX: usize = 20;

pub struct File {
    pub name: String,
    pub media_type: &'static str,
    pub data: Vec<u8>,
}

pub enum Got {
    File(File),
    /// (코드, 한 줄)
    No(u16, &'static str),
}

/// 파일 이름에 못 쓰는 글자를 뺀다. 비면 `empty`.
pub(crate) fn file_name(parts: &[&str], ext: &str, empty: &str) -> String {
    let clean = |s: &str| {
        let kept: String = s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
        kept.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect::<String>()
    };
    let name = parts.iter().map(|p| clean(p)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" - ");
    format!("{}.{ext}", if name.is_empty() { empty } else { name.trim_end_matches('.') })
}

/// 이미 읽은 항목(`/item` 첫 쪽)의 본문 전체. `/item` 은 긴 본문을 쪽으로 나눠 준다.
pub(crate) fn whole(get_api: Get<'_>, id: &str, it: &Value) -> R<String> {
    let mut text = s_of(get(it, "body")?).unwrap_or_default().to_owned();
    let parts = get(it, "body_parts")?;
    let parts = if truthy(parts) { int_of(parts)?.parse::<usize>().unwrap_or(1) } else { 1 };
    for part in 2..=parts {
        text.push_str(s_of(get(&get_api(&format!("/item?id={id}&part={part}"))?, "body")?).unwrap_or_default());
    }
    Ok(text)
}

/// API 가 거절하면 `None`(그 자리는 글자 그대로 둔다).
fn read(get_api: Get<'_>, path: &str) -> R<Option<Value>> {
    match get_api(path) {
        Ok(v) => Ok(Some(v)),
        Err(Stop::Api(..)) => Ok(None),
        Err(other) => Err(other),
    }
}

/// 끼운 노트 한 장: 굵은 제목 줄과 본문 전체. 펼 수 없으면 `None`.
fn embedded(get_api: Get<'_>, me: &str, name: &str) -> R<Option<String>> {
    let Some(found) = read(get_api, &format!("/names?{}", urlencode(&[("q", name), ("exact", "1"), ("limit", "5")])))? else {
        return Ok(None);
    };
    let [one] = items(&found)? else { return Ok(None) };
    let id = id_of(one, "id")?;
    if !is(get(one, "kind")?, "note") || id == me {
        return Ok(None);
    }
    let Some(it) = read(get_api, &format!("/item?id={id}"))? else { return Ok(None) };
    if is(get(&it, "status")?, "cancelled") {
        return Ok(None);
    }
    let text = match whole(get_api, &id, &it) {
        Ok(t) => t,
        Err(Stop::Api(..)) => return Ok(None),
        Err(other) => return Err(other),
    };
    let title = s_of(at(&it, "title")?)?.trim();
    Ok(Some(format!("**{title}**\n\n{}", without_title_line(&text, title).trim())))
}

/// 한 줄 안의 그림(`![설명](/img/번호)`)을 「[그림: 설명]」으로.
fn pictures(line: &str) -> String {
    let (mut out, mut rest) = (String::new(), line);
    while let Some(i) = rest.find("![") {
        let after = &rest[i + 2..];
        let cut =
            after.find("](/img/").filter(|a| !after[..*a].contains(['[', ']'])).and_then(|a| after[a..].find(')').map(|z| (a, a + z + 1)));
        out += &rest[..i];
        match cut {
            Some((a, end)) => {
                let alt = after[..a].trim();
                out += &if alt.is_empty() { "[그림]".to_owned() } else { format!("[그림: {alt}]") };
                rest = &after[end..];
            }
            None => {
                out += "![";
                rest = after;
            }
        }
    }
    out + rest
}

/// 묶기 전 본문: 끼운 노트를 펴고 그림을 글로 바꾼다. 코드 울타리 안은 그대로 둔다.
fn flat(get_api: Get<'_>, me: &str, text: &str) -> R<String> {
    let (mut out, mut fence, mut filled) = (String::with_capacity(text.len()), false, 0);
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            out += line;
        } else if fence {
            out += line;
        } else {
            let name = t.strip_prefix("![[").and_then(|n| n.strip_suffix("]]")).map(str::trim);
            let name = name.filter(|n| filled < EMBEDS_MAX && !n.is_empty() && !n.contains(['[', ']', '#', '|']));
            match name.map(|n| embedded(get_api, me, n)).transpose()?.flatten() {
                Some(note) => {
                    filled += 1;
                    out += &note;
                }
                None => out += &pictures(line),
            }
        }
        out.push('\n');
    }
    Ok(out)
}

pub fn export(get_api: Get<'_>, id: &str, qs: &indexmap::IndexMap<String, Vec<String>>) -> R<Got> {
    let asked = qs.get("format").and_then(|v| v.first()).map_or("", String::as_str);
    let format = Format::named(asked);
    if format.is_none() && asked != "md" {
        return Ok(Got::No(400, "format 은 docx, pdf, epub, hwpx, txt, md 가운데 하나예요"));
    }
    let it = match get_api(&format!("/item?id={id}")) {
        Ok(it) => it,
        Err(Stop::Api(Status::Code(400 | 404), _)) => return Ok(Got::No(404, "그런 노트가 없어요")),
        Err(Stop::Api(..)) => return Ok(Got::No(502, "api")),
        Err(other) => return Err(other),
    };
    if !is(at(&it, "kind")?, "note") {
        return Ok(Got::No(404, "노트만 파일로 받을 수 있어요"));
    }
    let title = s_of(at(&it, "title")?)?.trim();
    let text = match whole(get_api, id, &it) {
        Ok(t) => t,
        Err(Stop::Api(..)) => return Ok(Got::No(502, "api")),
        Err(other) => return Err(other),
    };
    let Some(format) = format else {
        return Ok(Got::File(File {
            name: file_name(&[title], "md", "노트"),
            media_type: "text/markdown; charset=utf-8",
            data: text.into_bytes(),
        }));
    };
    // 제목은 맨 위에 한 번만: 본문 첫 줄이 같은 `# 제목` 이면 뺀다
    let body = flat(get_api, id, &without_title_line(&text, title))?;
    let book = Book { title: title.to_owned(), parts: vec![Part { heading: None, depth: 1, body }] };
    let data = compile(&book, format).map_err(crash)?;
    Ok(Got::File(File { name: file_name(&[title], format.ext(), "노트"), media_type: format.media_type(), data }))
}

#[cfg(test)]
mod tests {
    use super::{file_name, pictures};

    #[test]
    fn test_file_name_drops_path_marks_and_falls_back() {
        assert_eq!(file_name(&["달의 뒷면", "3화 a/b: \"끝\"?"], "docx", "원고"), "달의 뒷면 - 3화 a b 끝.docx");
        assert_eq!(file_name(&["///", ""], "pdf", "원고"), "원고.pdf");
        assert_eq!(file_name(&["끝."], "txt", "노트"), "끝.txt");
    }

    #[test]
    fn test_pictures_become_words() {
        assert_eq!(pictures("앞 ![입구](/img/12) 뒤 ![](/img/3)"), "앞 [그림: 입구] 뒤 [그림]");
        // 그림이 아닌 것은 그대로
        assert_eq!(pictures("![[노트]] ![밖](https://a.example/x.png) !["), "![[노트]] ![밖](https://a.example/x.png) ![");
    }
}
