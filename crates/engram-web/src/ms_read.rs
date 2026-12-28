//! 원고 「이어 보기」(`GET /write/<원고>/read`, 2026-12-29 옛 화면 `/write/<원고>?view=read` 에서 옮김). 읽기뿐이다. HTML 은 `parts::ms_more`.
//!
//! 넣는 글은 파일로 받기와 같다(`ms_file::kept`): 제외한 글과 휴지통의 글, 인물, 장소 같은 시트와 그 아래는 뺀다. 나무 차례대로 잇고
//! 장, 폴더, 회차(아래에 글이 있는 것도)는 큰 제목, 장면은 작은 제목이다. 글마다 글자 수가 있고 제목이 그 글 화면으로 간다.
//!
//! - `at`: 원고 안의 글. 주면 그 글과 그 아래만 읽는다(장 하나, 회차 하나). 없으면 원고 전체다.
//! - `from`: 이어 볼 첫 글. 글 화면의 「여기부터 이어 보기」가 이것이다. 앞 글은 건너뛰고 「처음부터」 링크를 단다.
//!
//! 한 번에 20만 자(공백 포함), 150 글까지 싣고(옛 화면과 같다) 넘으면 맨 아래 「더 보기」가 다음 글부터 잇는다.

use engram_core::json::Value;

use crate::Web;
use crate::api::bearer;
use crate::doc::{Doc, inline};
use crate::guard::Caller;
use crate::ledger::{get, id, list, n, s, won};
use crate::ms::{self, MsView, Page};
use crate::ms_file;
use crate::views::ms::{Ask, digits, fail, old_links, page, refused, tree_failed};
use crate::words;

/// 한 번에 싣는 글자 수(공백 포함)와 글 수(옛 화면 `READ_CHARS`, `READ_PIECES` 와 같다).
pub const READ_CHARS: i128 = 200_000;
pub const READ_PIECES: usize = 150;

pub fn read_path(book: &str) -> String {
    format!("{}/read", ms::book_path(book))
}

/// 이어 보기 주소. `at`(읽을 범위)과 `from`(첫 글)은 있을 때만 붙인다.
pub fn read_href(book: &str, at: Option<&str>, from: Option<&str>) -> String {
    let q: Vec<String> = [("at", at), ("from", from)].iter().filter_map(|(k, v)| v.map(|v| format!("{k}={v}"))).collect();
    if q.is_empty() { read_path(book) } else { format!("{}?{}", read_path(book), q.join("&")) }
}

/// 글 하나.
#[derive(Clone, Debug)]
pub struct ReadPiece {
    pub id: String,
    pub title: String,
    /// 맨 위 글을 0 으로 센 깊이.
    pub depth: usize,
    /// 큰 제목(장, 폴더, 회차, 아래에 글이 있는 것).
    pub head: bool,
    pub chars: i128,
    pub body: String,
    pub href: String,
}

#[derive(Clone, Debug)]
pub struct Reading {
    /// 고른 범위의 제목(원고 전체면 「이어 보기」).
    pub title: String,
    /// 고른 범위 전체의 글 수(장면과 회차)와 글자 수.
    pub pieces: usize,
    pub chars: i128,
    pub items: Vec<ReadPiece>,
    /// 앞에서 건너뛴 글 수와 처음부터 읽는 주소.
    pub skipped: usize,
    pub first: Option<String>,
    /// 다음에 이어 볼 주소와 남은 글 수.
    pub next: Option<String>,
    pub left: usize,
}

fn chars(r: &Value) -> i128 {
    n(r, "chars_sp").max(0)
}

/// 실을 글의 끝(한 번에 20만 자, 150 글까지. 첫 글은 길어도 싣는다).
pub fn cut(all: &[&Value], start: usize) -> usize {
    let (mut end, mut sum) = (start, 0);
    while end < all.len() && end - start < READ_PIECES {
        let c = chars(all[end]);
        if end > start && sum + c > READ_CHARS {
            break;
        }
        sum += c;
        end += 1;
    }
    end
}

pub async fn read_page(web: &Web, who: &Caller, book: &str, at: Option<&str>, from: Option<&str>, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web) {
        return d;
    }
    let at = at.filter(|a| *a != book);
    if at.is_some_and(|a| !digits(a)) || from.is_some_and(|f| !digits(f)) {
        return fail(404, "not_found", words::ms_say("ms_not_in_book"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let tree = match web.api.get(b.clone(), format!("/ms/tree?id={book}")).await {
        Ok(t) => t,
        Err(e) => return tree_failed(&e),
    };
    let book_title = get(&tree, "root").map_or("", |r| s(r, "title")).to_owned();
    let rows = list(&tree, "items");
    let Some(all) = ms_file::kept(rows, at) else { return fail(404, "not_found", words::ms_say("ms_not_in_book")) };
    let start = match from {
        None => 0,
        Some(f) => match all.iter().position(|r| id(r, "id") == f) {
            Some(i) => i,
            None => return fail(404, "not_found", words::ms_say("ms_not_in_book")),
        },
    };
    let end = cut(&all, start);
    let shown = &all[start..end];
    let texts = match ms_file::bodies(web, b, shown).await {
        Ok(t) => t,
        Err(e) => {
            let (status, code) = e.status();
            return Doc::fail(status, code, None);
        }
    };
    let top = all.iter().map(|r| ms_file::depth(r)).min().unwrap_or(1);
    let mut items = Vec::with_capacity(shown.len());
    for (r, body) in shown.iter().zip(texts) {
        let pid = id(r, "id");
        // 고른 장 자체는 맨 위 제목이 이미 말한다. 본문이 비었으면 줄을 따로 두지 않는다(옛 화면과 같다)
        if at == Some(pid.as_str()) && body.trim().is_empty() {
            continue;
        }
        items.push(ReadPiece {
            title: ms::heading(r),
            depth: ms_file::depth(r) - top,
            head: ms_file::holder(r),
            chars: chars(r),
            body,
            href: ms::piece_path(book, &pid),
            id: pid,
        });
    }
    let title = match at {
        Some(a) => rows.iter().find(|r| id(r, "id") == a).map(ms::heading).unwrap_or_default(),
        None => words::MS_READ.to_owned(),
    };
    let reading = Reading {
        title: title.clone(),
        // 글 수는 차례 머리와 같이 장면과 회차만 센다
        pieces: all.iter().filter(|r| matches!(ms::role_of(r), "scene" | "episode" | "")).count(),
        chars: all.iter().map(|r| chars(r)).sum(),
        items,
        skipped: start,
        first: (start > 0).then(|| read_href(book, at, None)),
        next: all.get(end).map(|r| read_href(book, at, Some(&id(r, "id")))),
        left: all.len() - end,
    };
    let view = MsView {
        book: Some((book.to_owned(), book_title, ms::book_path(book))),
        page: Page::Read(Box::new(reading)),
        old: old_links(web, book, at),
    };
    let tab = if at.is_some() { format!("{title} {}", words::MS_READ) } else { format!("{} {}", view_title(&view), words::MS_READ) };
    page(who, read_href(book, at, from), tab, view, ask)
}

fn view_title(v: &MsView) -> &str {
    v.book.as_ref().map_or("", |b| b.1.as_str())
}

// --- .json, .md ---

pub fn to_json(r: &Reading) -> Value {
    let opt = |v: &Option<String>| v.as_deref().map_or(Value::Null, Value::str);
    Value::dict([
        ("kind", Value::str("read")),
        ("title", Value::str(&r.title)),
        ("pieces", Value::int(r.pieces as i128)),
        ("chars", Value::int(r.chars)),
        ("skipped", Value::int(r.skipped as i128)),
        ("first", opt(&r.first)),
        ("next", opt(&r.next)),
        ("left", Value::int(r.left as i128)),
        (
            "items",
            Value::List(
                r.items
                    .iter()
                    .map(|p| {
                        Value::dict([
                            ("id", Value::str(&p.id)),
                            ("title", Value::str(&p.title)),
                            ("depth", Value::int(p.depth as i128)),
                            ("head", Value::Bool(p.head)),
                            ("chars", Value::int(p.chars)),
                            ("href", Value::str(&p.href)),
                            ("body", Value::str(&p.body)),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

pub fn to_md(r: &Reading) -> String {
    let mut out = if r.title == words::MS_READ {
        format!("{}\n\n", words::ms_count(r.pieces, &won(r.chars)))
    } else {
        format!("{} | {}\n\n", words::MS_READ, words::ms_count(r.pieces, &won(r.chars)))
    };
    if r.items.is_empty() {
        out.push_str(&format!("{}\n\n", words::MS_READ_EMPTY));
    }
    if let Some(h) = &r.first {
        out.push_str(&format!("{} [{}]({h})\n\n", words::ms_skipped(r.skipped), words::MS_READ_FIRST));
    }
    for p in &r.items {
        let mark = if p.head { "##" } else { "###" };
        let size = if p.chars > 0 { format!(" | {}", words::ms_chars(&won(p.chars))) } else { String::new() };
        out.push_str(&format!("{mark} [{}]({}.md){size}\n\n", inline(&p.title), p.href));
        if !p.body.trim().is_empty() {
            out.push_str(p.body.replace("\r\n", "\n").trim_end());
            out.push_str("\n\n");
        }
    }
    if let Some(h) = &r.next {
        out.push_str(&format!("[{}]({h}) | {}\n\n", words::MS_READ_MORE, words::ms_left(r.left)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(at: &str, chars: i128) -> Value {
        Value::dict([("id", Value::Int(at.into())), ("chars_sp", Value::int(chars))])
    }

    #[test]
    fn a_page_stops_at_the_char_and_piece_limits() {
        let rows: Vec<Value> = (1..=5).map(|i| row(&i.to_string(), 90_000)).collect();
        let all: Vec<&Value> = rows.iter().collect();
        // 9만 자씩이면 둘까지(셋째는 20만 자를 넘는다), 첫 글은 길어도 싣는다
        assert_eq!(cut(&all, 0), 2);
        assert_eq!(cut(&all, 4), 5);
        let big = [row("9", 500_000)];
        assert_eq!(cut(&big.iter().collect::<Vec<_>>(), 0), 1);
        let many: Vec<Value> = (1..=200).map(|i| row(&i.to_string(), 10)).collect();
        assert_eq!(cut(&many.iter().collect::<Vec<_>>(), 0), READ_PIECES);
        assert_eq!(read_href("5", None, None), "/write/5/read");
        assert_eq!(read_href("5", Some("7"), Some("9")), "/write/5/read?at=7&from=9");
        assert_eq!(read_href("5", None, Some("9")), "/write/5/read?from=9");
    }
}
