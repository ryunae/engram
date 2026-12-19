//! 만든 파일을 다시 열어 본다: zip 안 파일, XML 이 읽히는가, 본문과 서식이 들었는가.
//! 워드·한글 앱에서 실제로 열리는지는 여기서 보지 못한다(사람이 본다).

use std::collections::HashSet;
use std::io::{Cursor, Read};

use engram_compile::{Book, Format, Part, compile};
use zip::{CompressionMethod, ZipArchive};

fn book() -> Book {
    let scene = |b: &str| Part { heading: None, depth: 2, body: b.to_owned() };
    Book {
        title: "달의 <뒷면> & 앞".to_owned(),
        parts: vec![
            Part {
                heading: Some("1화 낮은 달".to_owned()),
                depth: 1,
                body: "그는 **크게** 웃었다. *속으로는* 울었다.\n\n---\n「돌아올게.」".to_owned(),
            },
            Part { heading: Some("2화 빈 방".to_owned()), depth: 1, body: String::new() },
            scene("아침이었다."),
            scene("밤이었다.\u{0}\u{b}"),
        ],
    }
}

fn files(data: Vec<u8>) -> Vec<(String, CompressionMethod, String)> {
    let mut z = ZipArchive::new(Cursor::new(data)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut text = String::new();
            f.read_to_string(&mut text).unwrap();
            (f.name().unwrap().into_owned(), f.compression(), text)
        })
        .collect()
}

fn part<'a>(files: &'a [(String, CompressionMethod, String)], name: &str) -> &'a str {
    &files.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("{name} 없음")).2
}

/// 그 속성의 값 전부.
fn attrs(xml: &str, tag: &str, attr: &str) -> Vec<String> {
    let doc = roxmltree::Document::parse(xml).unwrap();
    doc.descendants()
        .filter(|n| n.has_tag_name(tag))
        .filter_map(|n| n.attributes().find(|a| a.name() == attr).map(|a| a.value().to_owned()))
        .collect()
}

#[test]
fn test_format_names_round_trip() {
    for f in Format::ALL {
        assert_eq!(Format::named(f.ext()), Some(f));
    }
    assert_eq!(Format::named("hwp"), None);
    assert_eq!(Format::named("DOCX"), None);
}

#[test]
fn test_docx_has_styles_runs_and_page_breaks() {
    let files = files(compile(&book(), Format::Docx).unwrap());
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(
        names,
        ["[Content_Types].xml", "_rels/.rels", "word/document.xml", "word/styles.xml", "word/_rels/document.xml.rels", "docProps/core.xml"]
    );
    for (name, _, text) in &files {
        roxmltree::Document::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    let doc = part(&files, "word/document.xml");
    assert_eq!(attrs(doc, "pStyle", "val"), ["Title", "Heading1", "SceneBreak", "Heading1"]);
    // 2화만 새 쪽에서 시작한다
    assert_eq!(doc.matches("<w:pageBreakBefore/>").count(), 1);
    assert!(doc.contains(r#"<w:r><w:rPr><w:b/><w:bCs/></w:rPr><w:t xml:space="preserve">크게</w:t></w:r>"#), "{doc}");
    assert!(doc.contains(r#"<w:r><w:rPr><w:i/><w:iCs/></w:rPr><w:t xml:space="preserve">속으로는</w:t></w:r>"#));
    assert!(doc.contains("달의 &lt;뒷면&gt; &amp; 앞") && doc.contains("「돌아올게.」") && doc.contains("밤이었다.</w:t>"));
    // 문서가 쓰는 스타일은 모두 styles.xml 에 있다
    let known: HashSet<String> = attrs(part(&files, "word/styles.xml"), "style", "styleId").into_iter().collect();
    assert!(attrs(doc, "pStyle", "val").iter().all(|s| known.contains(s)));
    assert!(part(&files, "docProps/core.xml").contains("<dc:title>달의 &lt;뒷면&gt; &amp; 앞</dc:title>"));
}

#[test]
fn test_hwpx_package_shape_and_references() {
    let files = files(compile(&book(), Format::Hwpx).unwrap());
    // mimetype 이 첫 파일이고 누르지 않았다
    assert_eq!((files[0].0.as_str(), files[0].1, files[0].2.as_str()), ("mimetype", CompressionMethod::Stored, "application/hwp+zip"));
    for name in [
        "version.xml",
        "Contents/header.xml",
        "Contents/section0.xml",
        "Contents/content.hpf",
        "settings.xml",
        "META-INF/container.xml",
        "META-INF/manifest.xml",
        "META-INF/container.rdf",
    ] {
        roxmltree::Document::parse(part(&files, name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    let (head, sec) = (part(&files, "Contents/header.xml"), part(&files, "Contents/section0.xml"));
    // 본문이 가리키는 글자 모양·문단 모양·스타일은 모두 header 에 있고, 적힌 개수와 맞다
    for (list, item, used_in, used) in [
        ("charProperties", "charPr", "run", "charPrIDRef"),
        ("paraProperties", "paraPr", "p", "paraPrIDRef"),
        ("styles", "style", "p", "styleIDRef"),
    ] {
        let ids: HashSet<String> = attrs(head, item, "id").into_iter().collect();
        assert_eq!(attrs(head, list, "itemCnt"), [ids.len().to_string()], "{list}");
        let refs = attrs(sec, used_in, used);
        assert!(!refs.is_empty() && refs.iter().all(|r| ids.contains(r)), "{used}: {refs:?}");
    }
    // 스타일이 가리키는 모양도 있다
    let paras: HashSet<String> = attrs(head, "paraPr", "id").into_iter().collect();
    assert!(attrs(head, "style", "paraPrIDRef").iter().all(|r| paras.contains(r)));
    // 구역 정의는 첫 문단에 한 번
    assert_eq!(sec.matches("<hp:secPr ").count(), 1);
    assert!(sec.find("<hp:secPr ").unwrap() < sec.find("<hp:t>").unwrap());
    assert_eq!(attrs(sec, "p", "pageBreak").iter().filter(|v| *v == "1").count(), 1);
    assert_eq!(attrs(sec, "p", "styleIDRef"), ["1", "2", "0", "5", "0", "2", "0", "0", "0"]);
    // 굵게는 1, 기울임은 2
    assert!(
        sec.contains(r#"<hp:run charPrIDRef="1"><hp:t>크게</hp:t></hp:run>"#)
            && sec.contains(r#"<hp:run charPrIDRef="2"><hp:t>속으로는</hp:t></hp:run>"#)
    );
    assert!(sec.contains("<hp:t>달의 &lt;뒷면&gt; &amp; 앞</hp:t>") && sec.contains("<hp:t>밤이었다.</hp:t>"));
    assert!(part(&files, "Preview/PrvText.txt").starts_with("달의 <뒷면> & 앞\r\n1화 낮은 달\r\n"));
}

#[test]
fn test_pdf_is_written_and_the_same_every_time() {
    let pdf = compile(&book(), Format::Pdf).unwrap();
    assert!(pdf.starts_with(b"%PDF-1.") && pdf.windows(5).rev().take(16).any(|w| w == b"%%EOF"));
    // 글꼴은 쓰인 글자만 들어간다(글꼴 파일 하나는 3.8MB)
    assert!(pdf.len() > 5_000 && pdf.len() < 400_000, "{}", pdf.len());
    for f in Format::ALL {
        assert_eq!(compile(&book(), f).unwrap(), compile(&book(), f).unwrap(), "{f:?}");
    }
}

#[test]
fn test_empty_book_still_makes_files() {
    for f in Format::ALL {
        assert!(!compile(&Book::default(), f).unwrap().is_empty(), "{f:?}");
    }
}

/// 각주 둘(하나는 굵은 글 안)과 2화에 하나.
fn noted() -> Book {
    let part = |h: &str, b: &str| Part { heading: Some(h.to_owned()), depth: 1, body: b.to_owned() };
    Book {
        title: "달".to_owned(),
        parts: vec![
            part("1화", "달[^1]은 **낮게[^달]** 떴다.\n\n[^1]: 첫 <풀이>.\n[^달]: *둘째* 풀이."),
            part("2화", "## 밤\n별[^1].\n\n[^1]: 셋째 풀이."),
        ],
    }
}

#[test]
fn test_txt_keeps_note_marks_as_written() {
    let got = String::from_utf8(compile(&noted(), Format::Txt).unwrap()).unwrap();
    assert!(got.contains("달[^1]은 낮게[^달] 떴다.\n\n[^1]: 첫 <풀이>.\n[^달]: 둘째 풀이.\n"), "{got}");
}

#[test]
fn test_docx_notes_are_word_footnotes() {
    let files = files(compile(&noted(), Format::Docx).unwrap());
    for (name, _, text) in &files {
        roxmltree::Document::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    let (doc, feet) = (part(&files, "word/document.xml"), part(&files, "word/footnotes.xml"));
    // 본문에는 번호 자리만 남고 풀이 줄과 표시는 없다
    assert_eq!(attrs(doc, "footnoteReference", "id"), ["1", "2", "3"]);
    assert!(!doc.contains("[^") && !doc.contains("풀이"), "{doc}");
    // 각주 파일: 구분선 둘과 각주 셋, 각주마다 제 번호 자리가 있다
    assert_eq!(attrs(feet, "footnote", "id"), ["-1", "0", "1", "2", "3"]);
    assert_eq!(feet.matches("<w:footnoteRef/>").count(), 3);
    assert!(feet.contains("첫 &lt;풀이&gt;.") && feet.contains("셋째 풀이."));
    assert!(feet.contains(r#"<w:r><w:rPr><w:i/><w:iCs/></w:rPr><w:t xml:space="preserve">둘째</w:t></w:r>"#), "{feet}");
    // 꾸러미가 각주 파일을 알고, 각주가 쓰는 스타일이 있다
    assert!(part(&files, "[Content_Types].xml").contains(r#"PartName="/word/footnotes.xml""#));
    let rels = part(&files, "word/_rels/document.xml.rels");
    assert_eq!(attrs(rels, "Relationship", "Target"), ["styles.xml", "footnotes.xml"]);
    assert_eq!(attrs(rels, "Relationship", "Id").into_iter().collect::<HashSet<_>>().len(), 2);
    let known: HashSet<String> = attrs(part(&files, "word/styles.xml"), "style", "styleId").into_iter().collect();
    assert!(attrs(feet, "pStyle", "val").iter().chain(&attrs(doc, "rStyle", "val")).all(|s| known.contains(s)));
}

#[test]
fn test_hwpx_notes_are_hangul_footnotes() {
    let files = files(compile(&noted(), Format::Hwpx).unwrap());
    let (head, sec) = (part(&files, "Contents/header.xml"), part(&files, "Contents/section0.xml"));
    roxmltree::Document::parse(sec).unwrap();
    assert_eq!(attrs(sec, "footNote", "number"), ["1", "2", "3"]);
    assert_eq!(attrs(sec, "autoNum", "num"), ["1", "2", "3"]);
    assert_eq!(attrs(sec, "autoNum", "numType"), ["FOOTNOTE"; 3]);
    // 각주는 묶음의 ctrl 안에 있고, 그 안에 문단 목록이 있다
    let doc = roxmltree::Document::parse(sec).unwrap();
    for note in doc.descendants().filter(|n| n.has_tag_name("footNote")) {
        assert!(note.parent().unwrap().has_tag_name("ctrl") && note.parent().unwrap().parent().unwrap().has_tag_name("run"));
        assert!(note.children().any(|c| c.has_tag_name("subList")));
    }
    assert!(
        sec.contains("<hp:t>첫 &lt;풀이&gt;.</hp:t>") && sec.contains(r#"<hp:run charPrIDRef="10"><hp:t>둘째</hp:t></hp:run>"#),
        "{sec}"
    );
    assert!(!sec.contains("[^"));
    // 각주가 가리키는 모양과 스타일도 header 에 있다
    for (item, used_in, used) in [("charPr", "run", "charPrIDRef"), ("paraPr", "p", "paraPrIDRef"), ("style", "p", "styleIDRef")] {
        let ids: HashSet<String> = attrs(head, item, "id").into_iter().collect();
        assert!(attrs(sec, used_in, used).iter().all(|r| ids.contains(r)), "{used}");
    }
}

#[test]
fn test_epub_package_shape_nav_and_notes() {
    let files = files(compile(&noted(), Format::Epub).unwrap());
    // mimetype 이 첫 파일이고 누르지 않았다
    assert_eq!((files[0].0.as_str(), files[0].1, files[0].2.as_str()), ("mimetype", CompressionMethod::Stored, "application/epub+zip"));
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "mimetype",
            "META-INF/container.xml",
            "OEBPS/content.opf",
            "OEBPS/nav.xhtml",
            "OEBPS/style.css",
            "OEBPS/title.xhtml",
            "OEBPS/ch001.xhtml",
            "OEBPS/ch002.xhtml"
        ]
    );
    for (name, _, text) in files.iter().filter(|f| f.0.ends_with("ml") || f.0.ends_with(".opf")) {
        roxmltree::Document::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    // container.xml 이 꾸러미를 가리킨다
    assert_eq!(attrs(part(&files, "META-INF/container.xml"), "rootfile", "full-path"), ["OEBPS/content.opf"]);
    // 꾸러미: EPUB 3, 이름·id·고친 시각이 있고, 적힌 파일은 모두 zip 안에 있으며, 읽는 차례는 제목 쪽 다음에 장들이다
    let opf = part(&files, "OEBPS/content.opf");
    assert_eq!(attrs(opf, "package", "version"), ["3.0"]);
    assert!(opf.contains("<dc:title>달</dc:title>") && opf.contains("<dc:language>ko</dc:language>"));
    assert!(opf.contains(r#"<dc:identifier id="book-id">urn:uuid:"#) && opf.contains(r#"<meta property="dcterms:modified">"#));
    assert_eq!(attrs(opf, "package", "unique-identifier"), ["book-id"]);
    let hrefs = attrs(opf, "item", "href");
    assert_eq!(hrefs.len() + 3, files.len());
    assert!(hrefs.iter().all(|h| names.contains(&format!("OEBPS/{h}").as_str())), "{hrefs:?}");
    assert_eq!(attrs(opf, "item", "properties"), ["nav"]);
    assert_eq!(attrs(opf, "itemref", "idref"), ["title", "ch001", "ch002"]);
    let ids: HashSet<String> = attrs(opf, "item", "id").into_iter().collect();
    assert!(attrs(opf, "itemref", "idref").iter().all(|r| ids.contains(r)));
    // 차례: 장마다 한 줄, 본문 안 제목은 그 장 아래. 가리키는 자리가 그 파일에 있다
    let nav = part(&files, "OEBPS/nav.xhtml");
    assert_eq!(attrs(nav, "nav", "type"), ["toc"]);
    assert!(
        nav.contains(
            r##"<ol><li><a href="ch001.xhtml#h1">1화</a></li><li><a href="ch002.xhtml#h2">2화</a><ol><li><a href="ch002.xhtml#h3">밤</a></li></ol></li></ol>"##
        ),
        "{nav}"
    );
    for href in attrs(nav, "a", "href") {
        let (file, id) = href.split_once('#').unwrap();
        assert!(part(&files, &format!("OEBPS/{file}")).contains(&format!(r#" id="{id}">"#)), "{href}");
    }
    assert!(part(&files, "OEBPS/title.xhtml").contains(r#"<h1 class="title">달</h1>"#));
    // 각주: 본문에 번호 링크, 그 장 파일 끝에 풀이. 번호는 책 전체로 잇는다
    let (one, two) = (part(&files, "OEBPS/ch001.xhtml"), part(&files, "OEBPS/ch002.xhtml"));
    assert!(one.contains(r##"<p>달<sup><a epub:type="noteref" id="fr1" href="#fn1">1</a></sup>은 <strong>낮게</strong><sup>"##), "{one}");
    assert!(one.contains(r##"<aside epub:type="footnote" id="fn1"><p><a href="#fr1">1)</a> 첫 &lt;풀이&gt;.</p></aside>"##));
    assert!(one.contains(r##"<aside epub:type="footnote" id="fn2"><p><a href="#fr2">2)</a> <em>둘째</em> 풀이.</p></aside></body>"##));
    assert!(two.contains(r##"href="#fn3">3</a>"##) && two.contains(r#"id="fn3""#) && !two.contains("fn1"));
    assert!(!one.contains("[^") && !two.contains("[^"));
}

#[test]
fn test_epub_without_title_or_headings_still_has_a_name_and_a_toc() {
    let book = Book { title: String::new(), parts: vec![Part { heading: None, depth: 1, body: "가.".to_owned() }] };
    for book in [book, Book::default()] {
        let files = files(compile(&book, Format::Epub).unwrap());
        assert!(part(&files, "OEBPS/content.opf").contains("<dc:title>원고</dc:title>"));
        assert_eq!(attrs(part(&files, "OEBPS/content.opf"), "itemref", "idref"), ["ch001"]);
        assert!(part(&files, "OEBPS/nav.xhtml").contains(r#"<ol><li><a href="ch001.xhtml">원고</a></li></ol>"#));
    }
}
