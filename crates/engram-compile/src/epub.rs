//! 전자책(`.epub`, EPUB 3). zip 안에 `mimetype`(첫 파일, 누르지 않음), `META-INF/container.xml`, `OEBPS/content.opf`(꾸러미),
//! `OEBPS/nav.xhtml`(차례), `OEBPS/style.css` 와 본문 xhtml 을 둔다. 원고 이름이 있으면 맨 앞에 제목 쪽(`title.xhtml`)이 하나 있고,
//! 본문은 1단계 제목마다 파일 하나다(`ch001.xhtml` …). 글꼴과 표지 그림은 넣지 않는다. 옛 차례(`toc.ncx`, EPUB 2)도 만들지 않는다.
//!
//! 각주는 본문에 번호 링크(`epub:type="noteref"`)를 두고 글은 그 장 파일 끝에 `aside`(`epub:type="footnote"`)로 둔다.
//! 보는 앱에 따라 누르면 그 자리에 뜨거나 장 끝으로 간다.
//!
//! 같은 글이면 같은 파일이 나오게 고친 시각(`dcterms:modified`)은 늘 같은 값이고 책 id 는 내용에서 만든다.

use std::hash::{DefaultHasher, Hash, Hasher};

use crate::pack::{x, zip};
use crate::text::{Block, Run};

const CONTAINER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

const CSS: &str = "body { line-height: 1.75; }
p { margin: 0; text-indent: 1em; text-align: justify; }
h1, h2, h3 { text-indent: 0; line-height: 1.4; }
h1 { font-size: 1.5em; margin: 0 0 1.5em; }
h2 { font-size: 1.25em; margin: 1.5em 0 0.75em; }
h3 { font-size: 1.05em; margin: 1em 0 0.5em; }
h1.title { font-size: 2em; text-align: center; margin-top: 30%; }
p.break { text-indent: 0; text-align: center; margin: 1em 0; }
aside { font-size: 0.85em; margin-top: 0.5em; }
aside p { text-indent: 0; }
";

/// xhtml 한 쪽.
fn page(title: &str, body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="ko" lang="ko"><head><meta charset="utf-8"/><title>{}</title><link rel="stylesheet" type="text/css" href="style.css"/></head><body>{body}</body></html>"#,
        x(title)
    )
}

fn marked(r: &Run) -> String {
    let (open, close) = match (r.bold, r.italic) {
        (true, true) => ("<strong><em>", "</em></strong>"),
        (true, false) => ("<strong>", "</strong>"),
        (false, true) => ("<em>", "</em>"),
        (false, false) => ("", ""),
    };
    format!("{open}{}{close}", x(&r.text))
}

/// 차례의 `li` 들. 단계가 깊어지면 앞 제목의 아래로 들어간다. `toc` 는 (단계, 글, 주소)다.
fn nest(toc: &[(u8, String, String)], at: &mut usize, level: u8) -> String {
    let mut out = String::new();
    while let Some((l, text, href)) = toc.get(*at) {
        if *l < level {
            break;
        }
        *at += 1;
        let kids = nest(toc, at, *l + 1);
        let kids = if kids.is_empty() { kids } else { format!("<ol>{kids}</ol>") };
        out.push_str(&format!(r#"<li><a href="{href}">{}</a>{kids}</li>"#, x(text)));
    }
    out
}

/// 내용에서 만든 책 id(`urn:uuid:` 뒤). 같은 글이면 같은 값이다.
fn book_id(title: &str, chapters: &[String]) -> String {
    let half = |salt: u8| {
        let mut h = DefaultHasher::new();
        (salt, title, chapters).hash(&mut h);
        h.finish()
    };
    let hex = format!("{:016x}{:016x}", half(0), half(1));
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

pub fn write(title: &str, blocks: &[Block]) -> Result<Vec<u8>, String> {
    // 장 파일들의 body. `cur` 는 쓰고 있는 장, `feet` 는 그 장의 각주다
    let mut chapters: Vec<String> = Vec::new();
    let (mut cur, mut feet) = (String::new(), String::new());
    let close = |cur: &mut String, feet: &mut String, chapters: &mut Vec<String>| {
        if !cur.is_empty() {
            chapters.push(format!("{cur}{feet}"));
            cur.clear();
            feet.clear();
        }
    };
    let mut toc: Vec<(u8, String, String)> = Vec::new();
    let (mut cover, mut notes) = (None, 0);
    for b in blocks {
        match b {
            Block::Title(t) => cover = Some(t.as_str()),
            Block::Heading { level, text, .. } => {
                if *level == 1 {
                    close(&mut cur, &mut feet, &mut chapters);
                }
                let id = toc.len() + 1;
                toc.push((*level, text.clone(), format!("ch{:03}.xhtml#h{id}", chapters.len() + 1)));
                cur.push_str(&format!(r#"<h{level} id="h{id}">{}</h{level}>"#, x(text)));
            }
            Block::Para(runs) => {
                cur.push_str("<p>");
                for r in runs {
                    let Some(note) = &r.note else {
                        cur.push_str(&marked(r));
                        continue;
                    };
                    notes += 1;
                    cur.push_str(&format!(r##"<sup><a epub:type="noteref" id="fr{notes}" href="#fn{notes}">{notes}</a></sup>"##));
                    let text: String = note.iter().map(marked).collect();
                    feet.push_str(&format!(
                        r##"<aside epub:type="footnote" id="fn{notes}"><p><a href="#fr{notes}">{notes})</a> {text}</p></aside>"##
                    ));
                }
                cur.push_str("</p>");
            }
            Block::Blank { lines } if *lines >= 2 => cur.push_str("<p><br/></p>"),
            Block::Blank { .. } => {}
            Block::Break => cur.push_str(r#"<p class="break">* * *</p>"#),
        }
    }
    close(&mut cur, &mut feet, &mut chapters);
    // 꾸러미에는 읽을 쪽이 하나는 있어야 한다
    if chapters.is_empty() && cover.is_none() {
        chapters.push(String::new());
    }
    // 책 이름은 비울 수 없다. 원고 이름이 없으면(글 하나만 받을 때) 첫 제목을 쓴다
    let name = cover.or(toc.first().map(|t| t.1.as_str())).unwrap_or("원고").to_owned();

    // (이름, 내용). 꾸러미의 차례대로
    let mut pages: Vec<(String, String)> = Vec::new();
    if let Some(t) = cover {
        pages.push(("title".to_owned(), page(&name, &format!(r#"<h1 class="title">{}</h1>"#, x(t)))));
    }
    for (n, body) in chapters.iter().enumerate() {
        pages.push((format!("ch{:03}", n + 1), page(&name, body)));
    }
    // 차례도 비울 수 없다. 제목 줄이 하나도 없으면 책 이름 한 줄이다
    if toc.is_empty() {
        toc.push((1, name.clone(), format!("{}.xhtml", pages[0].0)));
    }
    let nav = page(&name, &format!(r#"<nav epub:type="toc" id="toc"><h1>차례</h1><ol>{}</ol></nav>"#, nest(&toc, &mut 0, 0)));
    let items: String =
        pages.iter().map(|(id, _)| format!(r#"<item id="{id}" href="{id}.xhtml" media-type="application/xhtml+xml"/>"#)).collect();
    let spine: String = pages.iter().map(|(id, _)| format!(r#"<itemref idref="{id}"/>"#)).collect();
    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="book-id" xml:lang="ko"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="book-id">urn:uuid:{}</dc:identifier><dc:title>{}</dc:title><dc:language>ko</dc:language><meta property="dcterms:modified">2000-01-01T00:00:00Z</meta></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="css" href="style.css" media-type="text/css"/>{items}</manifest><spine>{spine}</spine></package>"#,
        book_id(title, &chapters),
        x(&name)
    );
    let names: Vec<String> = pages.iter().map(|(id, _)| format!("OEBPS/{id}.xhtml")).collect();
    let mut files: Vec<(&str, &[u8], bool)> = vec![
        ("mimetype", b"application/epub+zip", false),
        ("META-INF/container.xml", CONTAINER.as_bytes(), true),
        ("OEBPS/content.opf", opf.as_bytes(), true),
        ("OEBPS/nav.xhtml", nav.as_bytes(), true),
        ("OEBPS/style.css", CSS.as_bytes(), true),
    ];
    files.extend(names.iter().zip(&pages).map(|(name, (_, text))| (name.as_str(), text.as_bytes(), true)));
    zip(&files)
}
