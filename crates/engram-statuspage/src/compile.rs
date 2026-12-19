//! 원고 받기(`/write/<원고 id>/export`). 넣을 글을 API 에서 읽어 `engram-compile` 에 넘기고 파일을 돌려준다. 읽기뿐이다.
//!
//! - `format`: `txt`, `docx`, `hwpx`, `pdf`, `epub`
//! - `at`: 원고 안의 글 id. 주면 그 글과 그 아래만 묶는다(회차 하나, 장 하나). 없으면 원고 전체다.
//!
//! 넣는 글은 글자 수 세기와 같다: 「제외」한 글과 취소한 글, 그 아래는 뺀다(`/ms/tree` 의 `counted`).
//! 인물·장소 같은 시트와 그 아래도 원고 글이 아니라 뺀다. 장·폴더·회차는 제목 줄이 되고 장면은 본문만 나간다.
//!
//! 원고 화면의 「이어 보기」(`/write/<원고 id>?view=read`)도 같은 글을 같은 차례로 읽는다(`reading`). 화면에는 장면도 제목 줄이 있다.

use engram_cli::Status;
use engram_compile::{Book, Format, Part, compile};

use crate::screen::{Get, fetch_concurrently};
use crate::v::*;

/// 원고 글이 아닌 역할. 묶지 않는다.
const SHEETS: [&str; 5] = ["character", "place", "item", "lore", "collection"];
/// 본문을 한 번에 읽는 글 수.
const AT_ONCE: usize = 6;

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

/// 파일 이름에 못 쓰는 글자를 뺀다. 비면 `원고`.
fn file_name(parts: &[&str], ext: &str) -> String {
    let clean = |s: &str| {
        let kept: String = s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
        kept.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect::<String>()
    };
    let name = parts.iter().map(|p| clean(p)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" - ");
    format!("{}.{ext}", if name.is_empty() { "원고" } else { name.trim_end_matches('.') })
}

/// 제목 줄. 회차는 「3화 제목」이고, 제목이 이미 그 번호로 시작하면 한 번만 적는다.
pub(crate) fn heading(row: &Value) -> R<String> {
    let title = s_of(get(row, "title")?).unwrap_or_default().trim().to_owned();
    let no = get(row, "episode_no")?;
    if !is(get(row, "role")?, "episode") || !truthy(no) {
        return Ok(title);
    }
    let word = format!("{}화", int_of(no)?);
    Ok(if title.starts_with(&word) { title } else { format!("{word} {title}").trim().to_owned() })
}

/// 본문 전체. `/item` 은 긴 본문을 쪽으로 나눠 준다.
pub(crate) fn body(get_api: Get<'_>, id: &str) -> R<Value> {
    let it = get_api(&format!("/item?id={id}"))?;
    let mut text = s_of(get(&it, "body")?).unwrap_or_default().to_owned();
    let parts = get(&it, "body_parts")?;
    let parts = if truthy(parts) { int_of(parts)?.parse::<usize>().unwrap_or(1) } else { 1 };
    for part in 2..=parts {
        text.push_str(s_of(get(&get_api(&format!("/item?id={id}&part={part}"))?, "body")?).unwrap_or_default());
    }
    Ok(Value::str(text))
}

fn depth(r: &Value) -> R<usize> {
    Ok(int_of(at(r, "depth")?)?.parse().unwrap_or(1))
}

/// 제목 줄이 되는 글: 아래에 글이 있거나 장·폴더·회차다.
fn holder(r: &Value) -> R<bool> {
    Ok(truthy(get(r, "kids")?) || ["chapter", "folder", "episode"].iter().any(|k| is(get(r, "role").unwrap_or(&Value::Null), k)))
}

/// 묶을 줄(`/ms/tree` 의 `items` 에서). `at_id` 를 주면 그 글과 그 아래만이다. 그런 글이 없으면 `None`.
/// 시트와 그 아래, 세지 않는 글(「제외」, 취소)은 뺀다.
pub(crate) fn kept<'a>(rows: &'a [Value], at_id: Option<&str>) -> R<Option<Vec<&'a Value>>> {
    // 고른 글과 그 아래. 원고 전체면 모든 줄
    let rows: &[Value] = match at_id {
        None => rows,
        Some(a) => {
            let mut from = None;
            for (i, r) in rows.iter().enumerate() {
                if id_of(r, "id")? == a {
                    from = Some(i);
                    break;
                }
            }
            let Some(from) = from else { return Ok(None) };
            let top = depth(&rows[from])?;
            let mut to = from + 1;
            while to < rows.len() && depth(&rows[to])? > top {
                to += 1;
            }
            &rows[from..to]
        }
    };
    // 시트와 그 아래를 뺀다. `skip` 은 지금 빼고 있는 시트의 깊이다
    let (mut kept, mut skip) = (Vec::new(), None);
    for r in rows {
        let d = depth(r)?;
        if skip.is_some_and(|s| d > s) {
            continue;
        }
        skip = None;
        if SHEETS.iter().any(|s| is(get(r, "role").unwrap_or(&Value::Null), s)) {
            skip = Some(d);
        } else if truthy(get(r, "counted")?) {
            kept.push(r);
        }
    }
    Ok(Some(kept))
}

/// 글들의 본문 전체. id → 본문.
fn bodies(get_api: Get<'_>, rows: &[&Value]) -> R<indexmap::IndexMap<String, String>> {
    let mut out = indexmap::IndexMap::new();
    for chunk in rows.chunks(AT_ONCE) {
        let ids = chunk.iter().map(|r| id_of(r, "id")).collect::<R<Vec<String>>>()?;
        let jobs = ids.iter().cloned().map(|id| (id.clone(), Box::new(move || body(get_api, &id)) as _)).collect();
        let got = fetch_concurrently(jobs)?;
        for id in ids {
            let text = s_of(at(&got, &id)?)?.to_owned();
            out.insert(id, text);
        }
    }
    Ok(out)
}

/// 「이어 보기」가 한 번에 보이는 글자 수(공백 포함)와 글 수. 넘으면 「더 보기」로 잇는다.
/// ponytail: 20만 자는 어림값이다. 아이폰에서 버벅이면 줄인다.
pub const READ_CHARS: i128 = 200_000;
pub const READ_PIECES: usize = 150;

/// 「이어 보기」에 그릴 글. `tree` 는 `/ms/tree`, `at_id` 는 고른 글(원고 자체면 `None`), `from` 은 이어 볼 첫 글이다(없으면 맨 앞).
/// 그런 글이 없으면 `None`. 답은 `{"items": [{"id", "title", "depth", "head", "chars", "body"}], "next", "skipped", "left", "pieces", "chars"}`:
/// `depth` 는 맨 위 글을 0 으로 센 깊이, `head` 는 장·폴더·회차인가, `next` 는 다음에 이어 볼 글(없으면 null),
/// `skipped`·`left` 는 앞에서 건너뛴 글 수와 뒤에 남은 글 수, `pieces`·`chars` 는 고른 범위 전체의 글 수와 글자 수다.
pub fn reading(get_api: Get<'_>, tree: &Value, at_id: Option<&str>, from: Option<&str>) -> R<Option<Value>> {
    let Some(all) = kept(items(at(tree, "items")?)?, at_id)? else { return Ok(None) };
    let chars = |r: &Value| -> R<i128> { Ok(if truthy(get(r, "chars_sp")?) { num(at(r, "chars_sp")?)? } else { 0 }) };
    let start = match from {
        None => 0,
        Some(f) => {
            let mut found = None;
            for (i, r) in all.iter().enumerate() {
                if id_of(r, "id")? == f {
                    found = Some(i);
                    break;
                }
            }
            let Some(i) = found else { return Ok(None) };
            i
        }
    };
    let int = |n: i128| Value::Int(n.to_string());
    let (mut end, mut sum) = (start, 0);
    while end < all.len() && end - start < READ_PIECES {
        let c = chars(all[end])?;
        if end > start && sum + c > READ_CHARS {
            break;
        }
        sum += c;
        end += 1;
    }
    let shown = &all[start..end];
    let texts = bodies(get_api, shown)?;
    let top = all.iter().map(|r| depth(r)).collect::<R<Vec<_>>>()?.into_iter().min().unwrap_or(1);
    let mut list = Vec::with_capacity(shown.len());
    for r in shown {
        let id = id_of(r, "id")?;
        list.push(Value::dict([
            ("id", Value::str(&id)),
            ("title", Value::Str(heading(r)?)),
            ("depth", int((depth(r)? - top) as i128)),
            ("head", Value::Bool(holder(r)?)),
            ("chars", int(chars(r)?)),
            ("body", Value::Str(texts.get(&id).cloned().unwrap_or_default())),
        ]));
    }
    let mut total = 0;
    for r in &all {
        total += chars(r)?;
    }
    Ok(Some(Value::dict([
        ("items", Value::List(list)),
        ("next", all.get(end).map_or(Ok(Value::Null), |r| id_of(r, "id").map(Value::Str))?),
        ("skipped", int(start as i128)),
        ("left", int((all.len() - end) as i128)),
        ("pieces", int(all.len() as i128)),
        ("chars", int(total)),
    ])))
}

pub fn export(get_api: Get<'_>, root: &str, qs: &indexmap::IndexMap<String, Vec<String>>) -> R<Got> {
    let one = |k: &str| qs.get(k).and_then(|v| v.first()).map(String::as_str);
    let Some(format) = one("format").and_then(Format::named) else {
        return Ok(Got::No(400, "format 은 txt, docx, hwpx, pdf, epub 가운데 하나예요"));
    };
    let at_id = one("at").filter(|a| *a != root);
    if at_id.is_some_and(|a| a.is_empty() || a.len() > 18 || !a.bytes().all(|b| b.is_ascii_digit())) {
        return Ok(Got::No(404, "그런 글이 없어요"));
    }
    let tree = match get_api(&format!("/ms/tree?id={root}")) {
        Ok(t) => t,
        Err(Stop::Api(Status::Code(400 | 404), _)) => return Ok(Got::No(404, "그런 원고가 없어요")),
        Err(Stop::Api(..)) => return Ok(Got::No(502, "api")),
        Err(other) => return Err(other),
    };
    let book = s_of(at(at(&tree, "root")?, "title")?)?.to_owned();
    let Some(kept) = kept(items(at(&tree, "items")?)?, at_id)? else { return Ok(Got::No(404, "그런 글이 없어요")) };
    if kept.is_empty() {
        return Ok(Got::No(404, "묶을 글이 없어요. '제외'한 글과 시트는 넣지 않아요"));
    }
    let texts = match bodies(get_api, &kept) {
        Ok(t) => t,
        Err(Stop::Api(..)) => return Ok(Got::No(502, "api")),
        Err(other) => return Err(other),
    };
    let mut parts = Vec::with_capacity(kept.len());
    for r in &kept {
        parts.push(Part {
            heading: holder(r)?.then(|| heading(r)).transpose()?,
            depth: depth(r)?,
            body: texts.get(&id_of(r, "id")?).cloned().unwrap_or_default(),
        });
    }
    // 글 하나만 받을 때는 그 글의 제목이 맨 위 제목이라 원고 이름을 따로 적지 않는다
    let first = kept[0];
    let (title, name) = match at_id {
        None => (book.clone(), file_name(&[&book], format.ext())),
        Some(_) => {
            let own = heading(first)?;
            (if parts[0].heading.is_some() { String::new() } else { own.clone() }, file_name(&[&book, &own], format.ext()))
        }
    };
    let data = compile(&Book { title, parts }, format).map_err(crash)?;
    Ok(Got::File(File { name, media_type: format.media_type(), data }))
}

#[cfg(test)]
mod tests {
    use super::file_name;

    #[test]
    fn test_file_name_drops_path_marks_and_falls_back() {
        assert_eq!(file_name(&["달의 뒷면", "3화 a/b: \"끝\"?"], "docx"), "달의 뒷면 - 3화 a b 끝.docx");
        assert_eq!(file_name(&["///", ""], "pdf"), "원고.pdf");
        assert_eq!(file_name(&["끝."], "txt"), "끝.txt");
    }
}
