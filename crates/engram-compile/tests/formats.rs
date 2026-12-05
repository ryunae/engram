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
