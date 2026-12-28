//! 원고 파일로 받기(`GET /write/<원고>/export?format=&at=`, 2026-12-28 옛 화면 `compile.rs` 에서 옮김). 읽기뿐이다.
//!
//! - `format`: `txt`, `docx`, `hwpx`, `pdf`, `epub`
//! - `at`: 원고 안의 글. 주면 그 글과 그 아래만 묶는다(회차 하나, 장 하나). 없으면 원고 전체다.
//!
//! 넣는 글은 글자 수 세기와 같다: 「제외」한 글과 휴지통의 글, 그 아래는 뺀다(`/ms/tree` 의 `counted`). 인물, 장소 같은 시트와
//! 그 아래도 원고 글이 아니라 뺀다. 장, 폴더, 회차는 제목 줄이 되고 장면은 본문만 나간다. 묶기는 `engram-compile` 그대로다.
//! 옛 화면과 같은 파일이 나온다(같은 차례, 같은 제목 줄, 같은 파일 이름).

use axum::body::Body;
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::Response;
use engram_compile::{Book, Format, Part, compile};
use engram_core::json::Value;

use crate::Web;
use crate::api::{Api, ApiFail, bearer};
use crate::doc::Doc;
use crate::guard::Caller;
use crate::ledger::{get, id, list, n, s};
use crate::ms;
use crate::words;

/// 본문을 한 번에 읽는 글 수(옛 화면과 같다).
const AT_ONCE: usize = 6;

/// 제목 줄이 되는 글: 아래에 글이 있거나 장, 폴더, 회차다.
pub(crate) fn holder(r: &Value) -> bool {
    n(r, "kids") > 0 || ["chapter", "folder", "episode"].contains(&ms::role_of(r))
}

pub(crate) fn depth(r: &Value) -> usize {
    n(r, "depth").max(1) as usize
}

/// 묶을 줄. `at` 을 주면 그 글과 그 아래만이다. 그런 글이 없으면 `None`. 시트와 그 아래, 세지 않는 글은 뺀다.
pub fn kept<'a>(rows: &'a [Value], at: Option<&str>) -> Option<Vec<&'a Value>> {
    let rows: &[Value] = match at {
        None => rows,
        Some(a) => {
            let from = rows.iter().position(|r| id(r, "id") == a)?;
            let top = depth(&rows[from]);
            let to = rows[from + 1..].iter().position(|r| depth(r) <= top).map_or(rows.len(), |k| from + 1 + k);
            &rows[from..to]
        }
    };
    let (mut out, mut skip) = (Vec::new(), None);
    for r in rows {
        let d = depth(r);
        if skip.is_some_and(|x| d > x) {
            continue;
        }
        skip = None;
        if ms::is_sheet(r) {
            skip = Some(d);
        } else if matches!(get(r, "counted"), Some(Value::Bool(true))) {
            out.push(r);
        }
    }
    Some(out)
}

/// 파일 이름에 못 쓰는 글자를 뺀다(옛 화면 `file_name` 과 같다). 비면 `empty`.
pub fn file_name(parts: &[&str], ext: &str, empty: &str) -> String {
    let clean = |s: &str| {
        let kept: String = s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
        kept.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect::<String>()
    };
    let name = parts.iter().map(|p| clean(p)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" - ");
    format!("{}.{ext}", if name.is_empty() { empty } else { name.trim_end_matches('.') })
}

/// 글 하나의 본문 전체(쪽을 모두 잇는다). 읽는 사이 판이 바뀌면 처음부터 한 번 더 읽는다.
async fn whole(api: Api, b: Option<String>, at: String) -> Result<String, ApiFail> {
    for _ in 0..2 {
        let first = api.get(b.clone(), format!("/item?id={at}")).await?;
        let parts = n(&first, "body_parts").max(1);
        let version = id(&first, "version");
        let mut text = s(&first, "body").to_owned();
        let mut same = true;
        for part in 2..=parts {
            let p = api.get(b.clone(), format!("/item?id={at}&part={part}")).await?;
            if id(&p, "version") != version {
                same = false;
                break;
            }
            text.push_str(s(&p, "body"));
        }
        if same {
            return Ok(text);
        }
    }
    Err(ApiFail::Broken)
}

/// 글들의 본문 전체(나무 차례).
pub(crate) async fn bodies(web: &Web, b: Option<String>, rows: &[&Value]) -> Result<Vec<String>, ApiFail> {
    let mut out = Vec::with_capacity(rows.len());
    for chunk in rows.chunks(AT_ONCE) {
        let mut set = tokio::task::JoinSet::new();
        for (i, r) in chunk.iter().enumerate() {
            let (api, b, at) = (web.api.clone(), b.clone(), id(r, "id"));
            set.spawn(async move { (i, whole(api, b, at).await) });
        }
        let mut got = set.join_all().await;
        got.sort_by_key(|(i, _)| *i);
        for (_, text) in got {
            out.push(text?);
        }
    }
    Ok(out)
}

fn failed(status: u16, code: &'static str, text: &str) -> Doc {
    let mut d = Doc::fail(status, code, None);
    if let Some(f) = d.fail_mut() {
        f.text = text.to_owned();
    }
    d
}

/// 파일 하나. 못 만들면 거절 페이지(`Err`).
pub async fn export(web: &Web, who: &Caller, book: &str, format: Option<&str>, at: Option<&str>) -> Result<Response, Box<Doc>> {
    if let Some(d) = crate::views::ms::refused(web) {
        return Err(Box::new(d));
    }
    let Some(format) = format.and_then(Format::named) else {
        return Err(Box::new(failed(400, "bad_form", words::ms_say("ms_bad_format"))));
    };
    let at = at.filter(|a| *a != book);
    if at.is_some_and(|a| !crate::views::ms::digits(a)) {
        return Err(Box::new(failed(404, "not_found", words::ms_say("ms_not_in_book"))));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let tree = web.api.get(b.clone(), format!("/ms/tree?id={book}")).await.map_err(|e| Box::new(crate::views::ms::tree_failed(&e)))?;
    let title = get(&tree, "root").map_or("", |r| s(r, "title")).to_owned();
    let rows = list(&tree, "items");
    let Some(kept) = kept(rows, at) else { return Err(Box::new(failed(404, "not_found", words::ms_say("ms_not_in_book")))) };
    if kept.is_empty() {
        return Err(Box::new(failed(404, "not_found", words::ms_say("ms_no_files"))));
    }
    let texts = bodies(web, b, &kept).await.map_err(|e| {
        let (status, code) = e.status();
        Box::new(Doc::fail(status, code, None))
    })?;
    let parts: Vec<Part> =
        kept.iter().zip(texts).map(|(r, body)| Part { heading: holder(r).then(|| ms::heading(r)), depth: depth(r), body }).collect();
    // 글 하나만 받을 때는 그 글의 제목이 맨 위 제목이라 원고 이름을 따로 적지 않는다
    let (head, name) = match at {
        None => (title.clone(), file_name(&[&title], format.ext(), words::MS)),
        Some(_) => {
            let own = ms::heading(kept[0]);
            (if parts[0].heading.is_some() { String::new() } else { own.clone() }, file_name(&[&title, &own], format.ext(), words::MS))
        }
    };
    let data = compile(&Book { title: head, parts }, format).map_err(|_| Box::new(Doc::fail(500, "api_broken", None)))?;
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, format.media_type())
        .header(CONTENT_DISPOSITION, engram_base::media::disposition(&name))
        .header(CACHE_CONTROL, "no-store")
        .body(Body::from(data))
        .unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(at: &str, d: i128, role: &str, counted: bool) -> Value {
        Value::dict([
            ("id", Value::Int(at.into())),
            ("depth", Value::int(d)),
            ("role", Value::str(role)),
            ("title", Value::str("제목")),
            ("counted", Value::Bool(counted)),
            ("kids", Value::int(0)),
        ])
    }

    #[test]
    fn kept_rows_follow_the_old_screen() {
        let rows = vec![
            row("10", 1, "chapter", true),
            row("11", 2, "scene", true),
            row("12", 2, "scene", false),
            row("20", 1, "character", true),
            row("21", 2, "scene", true),
            row("30", 1, "episode", true),
        ];
        let ids = |v: Option<Vec<&Value>>| v.map(|v| v.iter().map(|r| id(r, "id")).collect::<Vec<_>>());
        assert_eq!(ids(kept(&rows, None)), Some(vec!["10".into(), "11".into(), "30".into()]));
        assert_eq!(ids(kept(&rows, Some("10"))), Some(vec!["10".into(), "11".into()]));
        assert_eq!(ids(kept(&rows, Some("20"))), Some(vec![]));
        assert_eq!(ids(kept(&rows, Some("99"))), None);
        assert!(holder(&rows[0]) && !holder(&rows[1]) && holder(&rows[5]));
    }

    #[test]
    fn file_names_drop_unsafe_chars() {
        assert_eq!(file_name(&["가나/다:라", "1화"], "txt", "원고"), "가나 다 라 - 1화.txt");
        assert_eq!(file_name(&["", " "], "pdf", "원고"), "원고.pdf");
        assert_eq!(file_name(&["끝."], "epub", "원고"), "끝.epub");
    }
}
