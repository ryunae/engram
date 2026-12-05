//! 워드(`.docx`). 글꼴은 넣지 않고 이름만 적는다(한글 「바탕」, 로마자 Times New Roman). 없는 기기에서는 워드가 다른 글꼴로 바꿔 보인다.
//! 스타일은 「표준」, 「제목」, 「제목 1~3」, 「장면 나눔」 여섯이다. 제목은 워드의 탐색 창과 목차에 잡힌다.

use crate::pack::{x, zip};
use crate::text::{Block, Run};

const TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;

const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// 크기는 반 포인트, 줄 간격은 240 이 한 줄이다.
fn styles() -> String {
    let heading = |id: &str, name: &str, level: u8, size: u32, before: u32, after: u32| {
        format!(
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="{before}" w:after="{after}"/><w:ind w:firstLineChars="0" w:firstLine="0"/><w:jc w:val="left"/><w:outlineLvl w:val="{}"/></w:pPr><w:rPr><w:b/><w:bCs/><w:sz w:val="{size}"/><w:szCs w:val="{size}"/></w:rPr></w:style>"#,
            level - 1
        )
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:eastAsia="바탕" w:cs="Times New Roman"/><w:sz w:val="21"/><w:szCs w:val="21"/><w:lang w:val="en-US" w:eastAsia="ko-KR"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="408" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/><w:pPr><w:widowControl w:val="0"/><w:ind w:firstLineChars="100" w:firstLine="210"/><w:jc w:val="both"/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:before="0" w:after="480"/><w:ind w:firstLineChars="0" w:firstLine="0"/><w:jc w:val="center"/></w:pPr><w:rPr><w:b/><w:bCs/><w:sz w:val="44"/><w:szCs w:val="44"/></w:rPr></w:style>{}{}{}<w:style w:type="paragraph" w:styleId="SceneBreak"><w:name w:val="Scene Break"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:before="240" w:after="240"/><w:ind w:firstLineChars="0" w:firstLine="0"/><w:jc w:val="center"/></w:pPr></w:style></w:styles>"#,
        heading("Heading1", "heading 1", 1, 32, 0, 360),
        heading("Heading2", "heading 2", 2, 26, 360, 180),
        heading("Heading3", "heading 3", 3, 22, 240, 120),
    )
}

fn run(r: &Run, out: &mut String) {
    let marks = format!("{}{}", if r.bold { "<w:b/><w:bCs/>" } else { "" }, if r.italic { "<w:i/><w:iCs/>" } else { "" });
    let props = if marks.is_empty() { String::new() } else { format!("<w:rPr>{marks}</w:rPr>") };
    out.push_str(&format!(r#"<w:r>{props}<w:t xml:space="preserve">{}</w:t></w:r>"#, x(&r.text)));
}

fn para(style: &str, extra: &str, runs: &[Run], out: &mut String) {
    let style = if style.is_empty() { String::new() } else { format!(r#"<w:pStyle w:val="{style}"/>"#) };
    out.push_str("<w:p>");
    if !style.is_empty() || !extra.is_empty() {
        out.push_str(&format!("<w:pPr>{style}{extra}</w:pPr>"));
    }
    for r in runs {
        run(r, out);
    }
    out.push_str("</w:p>");
}

fn document(blocks: &[Block]) -> String {
    let text = |t: &str| vec![Run { text: t.to_owned(), bold: false, italic: false }];
    let mut body = String::new();
    for b in blocks {
        match b {
            Block::Title(t) => para("Title", "", &text(t), &mut body),
            Block::Heading { level, text: t, fresh } => {
                para(&format!("Heading{level}"), if *fresh { "<w:pageBreakBefore/>" } else { "" }, &text(t), &mut body);
            }
            Block::Para(runs) => para("", "", runs, &mut body),
            Block::Blank { lines } if *lines >= 2 => para("", "", &[], &mut body),
            Block::Blank { .. } => {}
            Block::Break => para("SceneBreak", "", &text("* * *"), &mut body),
        }
    }
    // A4, 여백 위아래 30mm·좌우 25mm
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W}"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1701" w:right="1417" w:bottom="1701" w:left="1417" w:header="851" w:footer="992" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    )
}

fn core(title: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#,
        x(title)
    )
}

pub fn write(title: &str, blocks: &[Block]) -> Result<Vec<u8>, String> {
    let (doc, styles, core) = (document(blocks), styles(), core(title));
    zip(&[
        ("[Content_Types].xml", TYPES.as_bytes(), true),
        ("_rels/.rels", RELS.as_bytes(), true),
        ("word/document.xml", doc.as_bytes(), true),
        ("word/styles.xml", styles.as_bytes(), true),
        ("word/_rels/document.xml.rels", DOC_RELS.as_bytes(), true),
        ("docProps/core.xml", core.as_bytes(), true),
    ])
}
