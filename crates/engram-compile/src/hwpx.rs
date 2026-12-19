//! 한글(`.hwpx`, OWPML). zip 안에 `mimetype`(첫 파일, 누르지 않음), `Contents/header.xml`(글꼴·글자 모양·문단 모양·스타일),
//! `Contents/section0.xml`(본문)을 둔다. 옛 `.hwp`(바이너리)는 만들지 않는다.
//!
//! 글꼴은 넣지 않고 이름만 적는다(「함초롬바탕」, 한글에 딸려 온다). 줄 나눔 자리(`linesegarray`)는 적지 않는다. 한글이 열 때 다시 잡는다.
//! 크기 단위는 1/100 포인트(HWPUNIT, 1/7200 인치)다.
//! 각주는 한글의 각주(쪽 아래)로 들어간다: 본문 묶음 안 `hp:ctrl` > `hp:footNote` > `hp:subList` > 문단, 문단 맨 앞에 번호(`hp:autoNum`).

use crate::pack::{x, zip};
use crate::text::{Block, Run, plain};

const NS: &str = r#"xmlns:ha="http://www.hancom.co.kr/hwpml/2011/app" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hp10="http://www.hancom.co.kr/hwpml/2016/paragraph" xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core" xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" xmlns:hhs="http://www.hancom.co.kr/hwpml/2011/history" xmlns:hm="http://www.hancom.co.kr/hwpml/2011/master-page" xmlns:hpf="http://www.hancom.co.kr/schema/2011/hpf" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf/" xmlns:ooxmlchart="http://www.hancom.co.kr/hwpml/2016/ooxmlchart" xmlns:hwpunitchar="http://www.hancom.co.kr/hwpml/2016/HwpUnitChar" xmlns:epub="http://www.idpf.org/2007/ops" xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0""#;
const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>"#;

const VERSION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><hv:HCFVersion xmlns:hv="http://www.hancom.co.kr/hwpml/2011/version" tagetApplication="WORDPROCESSOR" major="5" minor="1" micro="1" buildNumber="0" os="1" xmlVersion="1.5" application="Hancom Office Hangul" appVersion="13, 0, 0, 1408 WIN32LEWindows_10"/>"#;
const CONTAINER: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><ocf:container xmlns:ocf="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:hpf="http://www.hancom.co.kr/schema/2011/hpf"><ocf:rootfiles><ocf:rootfile full-path="Contents/content.hpf" media-type="application/hwpml-package+xml"/><ocf:rootfile full-path="Preview/PrvText.txt" media-type="text/plain"/><ocf:rootfile full-path="META-INF/container.rdf" media-type="application/rdf+xml"/></ocf:rootfiles></ocf:container>"#;
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><odf:manifest xmlns:odf="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"/>"#;
const RDF: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about=""><ns0:hasPart xmlns:ns0="http://www.hancom.co.kr/hwpml/2016/meta/pkg#" rdf:resource="Contents/header.xml"/></rdf:Description><rdf:Description rdf:about="Contents/header.xml"><rdf:type rdf:resource="http://www.hancom.co.kr/hwpml/2016/meta/pkg#HeaderFile"/></rdf:Description><rdf:Description rdf:about=""><ns0:hasPart xmlns:ns0="http://www.hancom.co.kr/hwpml/2016/meta/pkg#" rdf:resource="Contents/section0.xml"/></rdf:Description><rdf:Description rdf:about="Contents/section0.xml"><rdf:type rdf:resource="http://www.hancom.co.kr/hwpml/2016/meta/pkg#SectionFile"/></rdf:Description><rdf:Description rdf:about=""><rdf:type rdf:resource="http://www.hancom.co.kr/hwpml/2016/meta/pkg#Document"/></rdf:Description></rdf:RDF>"#;
const SETTINGS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><ha:HWPApplicationSetting xmlns:ha="http://www.hancom.co.kr/hwpml/2011/app" xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0"><ha:CaretPosition listIDRef="0" paraIDRef="0" pos="0"/></ha:HWPApplicationSetting>"#;

const FONT: &str = "함초롬바탕";
const LANGS: [&str; 7] = ["HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER"];

/// 글자 모양: (크기, 굵게, 기울임). 번호가 `charPrIDRef` 다.
const CHARS: [(u32, bool, bool); 12] = [
    (1050, false, false), // 0 본문
    (1050, true, false),  // 1 굵게
    (1050, false, true),  // 2 기울임
    (1050, true, true),   // 3 굵게 기울임
    (2200, true, false),  // 4 원고 이름
    (1600, true, false),  // 5 제목 1
    (1300, true, false),  // 6 제목 2
    (1100, true, false),  // 7 제목 3
    (900, false, false),  // 8 각주
    (900, true, false),   // 9 각주 굵게
    (900, false, true),   // 10 각주 기울임
    (900, true, true),    // 11 각주 굵게 기울임
];

/// 문단 모양: (정렬, 첫 줄 들여쓰기, 위 간격, 아래 간격, 다음 문단과 붙임). 번호가 `paraPrIDRef` 다.
const PARAS: [(&str, u32, u32, u32, u8); 7] = [
    ("JUSTIFY", 1050, 0, 0, 0),   // 0 본문
    ("CENTER", 0, 0, 2400, 0),    // 1 원고 이름
    ("LEFT", 0, 0, 1800, 1),      // 2 제목 1
    ("LEFT", 0, 1800, 900, 1),    // 3 제목 2
    ("LEFT", 0, 1200, 600, 1),    // 4 제목 3
    ("CENTER", 0, 1200, 1200, 0), // 5 장면 나눔
    ("JUSTIFY", 0, 0, 0, 0),      // 6 각주
];

/// 스타일: (이름, 영문 이름, 문단 모양, 글자 모양).
const STYLES: [(&str, &str, usize, usize); 7] = [
    ("바탕글", "Normal", 0, 0),
    ("원고 이름", "Title", 1, 4),
    ("개요 1", "Outline 1", 2, 5),
    ("개요 2", "Outline 2", 3, 6),
    ("개요 3", "Outline 3", 4, 7),
    ("장면 나눔", "Scene Break", 5, 0),
    ("각주", "Footnote", 6, 8),
];

/// 일곱 언어 칸에 같은 값을 적는다.
fn langs(tag: &str, v: &str) -> String {
    let attrs: String = LANGS.iter().map(|l| format!(r#" {}="{v}""#, l.to_lowercase())).collect();
    format!("<hh:{tag}{attrs}/>")
}

fn header() -> String {
    let face = format!(
        r#"<hh:font id="0" face="{FONT}" type="TTF" isEmbedded="0"><hh:typeInfo familyType="FCAT_GOTHIC" weight="6" proportion="4" contrast="0" strokeVariation="1" armStyle="1" letterform="1" midline="1" xHeight="1"/></hh:font>"#
    );
    let fonts: String = LANGS.iter().map(|l| format!(r#"<hh:fontface lang="{l}" fontCnt="1">{face}</hh:fontface>"#)).collect();
    let border = |id: u8, fill: &str| {
        format!(
            r##"<hh:borderFill id="{id}" threeD="0" shadow="0" centerLine="NONE" breakCellSeparateLine="0"><hh:slash type="NONE" Crooked="0" isCounter="0"/><hh:backSlash type="NONE" Crooked="0" isCounter="0"/><hh:leftBorder type="NONE" width="0.1 mm" color="#000000"/><hh:rightBorder type="NONE" width="0.1 mm" color="#000000"/><hh:topBorder type="NONE" width="0.1 mm" color="#000000"/><hh:bottomBorder type="NONE" width="0.1 mm" color="#000000"/><hh:diagonal type="SOLID" width="0.1 mm" color="#000000"/>{fill}</hh:borderFill>"##
        )
    };
    let borders = format!(
        "{}{}",
        border(1, ""),
        border(2, r##"<hc:fillBrush><hc:winBrush faceColor="none" hatchColor="#999999" alpha="0"/></hc:fillBrush>"##)
    );
    let chars: String = CHARS
        .iter()
        .enumerate()
        .map(|(id, (height, bold, italic))| {
            format!(
                r##"<hh:charPr id="{id}" height="{height}" textColor="#000000" shadeColor="none" useFontSpace="0" useKerning="0" symMark="NONE" borderFillIDRef="2">{}{}{}{}{}{}{}<hh:underline type="NONE" shape="SOLID" color="#000000"/><hh:strikeout shape="NONE" color="#000000"/><hh:outline type="NONE"/><hh:shadow type="NONE" color="#C0C0C0" offsetX="10" offsetY="10"/></hh:charPr>"##,
                langs("fontRef", "0"),
                langs("ratio", "100"),
                langs("spacing", "0"),
                langs("relSz", "100"),
                langs("offset", "0"),
                if *italic { "<hh:italic/>" } else { "" },
                if *bold { "<hh:bold/>" } else { "" },
            )
        })
        .collect();
    let heads: String = (1..=7)
        .map(|n| {
            format!(
                r#"<hh:paraHead start="1" level="{n}" align="LEFT" useInstWidth="1" autoIndent="1" widthAdjust="0" textOffsetType="PERCENT" textOffset="50" numFormat="DIGIT" charPrIDRef="4294967295" checkable="0">^{n}.</hh:paraHead>"#
            )
        })
        .collect();
    let paras: String = PARAS
        .iter()
        .enumerate()
        .map(|(id, (align, indent, prev, next, keep))| {
            let margin = format!(
                r#"<hh:margin><hc:intent value="{indent}" unit="HWPUNIT"/><hc:left value="0" unit="HWPUNIT"/><hc:right value="0" unit="HWPUNIT"/><hc:prev value="{prev}" unit="HWPUNIT"/><hc:next value="{next}" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="PERCENT" value="170" unit="HWPUNIT"/>"#
            );
            format!(
                r#"<hh:paraPr id="{id}" tabPrIDRef="0" condense="0" fontLineHeight="0" snapToGrid="1" suppressLineNumbers="0" checked="0" textDir="LTR"><hh:align horizontal="{align}" vertical="BASELINE"/><hh:heading type="NONE" idRef="0" level="0"/><hh:breakSetting breakLatinWord="KEEP_WORD" breakNonLatinWord="BREAK_WORD" widowOrphan="0" keepWithNext="{keep}" keepLines="0" pageBreakBefore="0" lineWrap="BREAK"/><hh:autoSpacing eAsianEng="0" eAsianNum="0"/><hp:switch><hp:case hp:required-namespace="http://www.hancom.co.kr/hwpml/2016/HwpUnitChar">{margin}</hp:case><hp:default>{margin}</hp:default></hp:switch><hh:border borderFillIDRef="2" offsetLeft="0" offsetRight="0" offsetTop="0" offsetBottom="0" connect="0" ignoreMargin="0"/></hh:paraPr>"#
            )
        })
        .collect();
    let styles: String = STYLES
        .iter()
        .enumerate()
        .map(|(id, (name, eng, para, ch))| {
            format!(
                r#"<hh:style id="{id}" type="PARA" name="{name}" engName="{eng}" paraPrIDRef="{para}" charPrIDRef="{ch}" nextStyleIDRef="0" langID="1042" lockForm="0"/>"#
            )
        })
        .collect();
    format!(
        r#"{XML}<hh:head {NS} version="1.5" secCnt="1"><hh:beginNum page="1" footnote="1" endnote="1" pic="1" tbl="1" equation="1"/><hh:refList><hh:fontfaces itemCnt="{}">{fonts}</hh:fontfaces><hh:borderFills itemCnt="2">{borders}</hh:borderFills><hh:charProperties itemCnt="{}">{chars}</hh:charProperties><hh:tabProperties itemCnt="1"><hh:tabPr id="0" autoTabLeft="0" autoTabRight="0"/></hh:tabProperties><hh:numberings itemCnt="1"><hh:numbering id="1" start="0">{heads}</hh:numbering></hh:numberings><hh:paraProperties itemCnt="{}">{paras}</hh:paraProperties><hh:styles itemCnt="{}">{styles}</hh:styles></hh:refList><hh:compatibleDocument targetProgram="HWP201X"><hh:layoutCompatibility/></hh:compatibleDocument><hh:docOption><hh:linkinfo path="" pageInherit="0" footnoteInherit="0"/></hh:docOption><hh:trackchageConfig flags="56"/></hh:head>"#,
        LANGS.len(),
        CHARS.len(),
        PARAS.len(),
        STYLES.len(),
    )
}

/// 구역 정의. 본문 첫 문단의 첫 묶음에 든다. A4, 여백 위 20mm·아래 15mm·좌우 30mm, 머리말·꼬리말 15mm.
const SECTION: &str = r##"<hp:secPr id="" textDirection="HORIZONTAL" spaceColumns="1134" tabStop="8000" tabStopVal="4000" tabStopUnit="HWPUNIT" outlineShapeIDRef="1" memoShapeIDRef="0" textVerticalWidthHead="0" masterPageCnt="0"><hp:grid lineGrid="0" charGrid="0" wonggojiFormat="0"/><hp:startNum pageStartsOn="BOTH" page="0" pic="0" tbl="0" equation="0"/><hp:visibility hideFirstHeader="0" hideFirstFooter="0" hideFirstMasterPage="0" border="SHOW_ALL" fill="SHOW_ALL" hideFirstPageNum="0" hideFirstEmptyLine="0" showLineNumber="0"/><hp:lineNumberShape restartType="0" countBy="0" distance="0" startNumber="0"/><hp:pagePr landscape="WIDELY" width="59528" height="84186" gutterType="LEFT_ONLY"><hp:margin header="4252" footer="4252" gutter="0" left="8504" right="8504" top="5668" bottom="4252"/></hp:pagePr><hp:footNotePr><hp:autoNumFormat type="DIGIT" userChar="" prefixChar="" suffixChar=")" supscript="0"/><hp:noteLine length="-1" type="SOLID" width="0.12 mm" color="#000000"/><hp:noteSpacing betweenNotes="283" belowLine="567" aboveLine="850"/><hp:numbering type="CONTINUOUS" newNum="1"/><hp:placement place="EACH_COLUMN" beneathText="0"/></hp:footNotePr><hp:endNotePr><hp:autoNumFormat type="DIGIT" userChar="" prefixChar="" suffixChar=")" supscript="0"/><hp:noteLine length="14692344" type="SOLID" width="0.12 mm" color="#000000"/><hp:noteSpacing betweenNotes="0" belowLine="567" aboveLine="850"/><hp:numbering type="CONTINUOUS" newNum="1"/><hp:placement place="END_OF_DOCUMENT" beneathText="0"/></hp:endNotePr><hp:pageBorderFill type="BOTH" borderFillIDRef="1" textBorder="PAPER" headerInside="0" footerInside="0" fillArea="PAPER"><hp:offset left="1417" right="1417" top="1417" bottom="1417"/></hp:pageBorderFill><hp:pageBorderFill type="EVEN" borderFillIDRef="1" textBorder="PAPER" headerInside="0" footerInside="0" fillArea="PAPER"><hp:offset left="1417" right="1417" top="1417" bottom="1417"/></hp:pageBorderFill><hp:pageBorderFill type="ODD" borderFillIDRef="1" textBorder="PAPER" headerInside="0" footerInside="0" fillArea="PAPER"><hp:offset left="1417" right="1417" top="1417" bottom="1417"/></hp:pageBorderFill></hp:secPr><hp:ctrl><hp:colPr id="" type="NEWSPAPER" layout="LEFT" colCount="1" sameSz="1" sameGap="0"/></hp:ctrl>"##;

/// 각주 하나. 번호 모양은 구역 정의(`footNotePr`)와 같아야 한다. `suffixChar="41"` 은 `)` 의 글자 번호다.
fn note(no: usize, runs: &[Run], out: &mut String) {
    out.push_str(&format!(
        r#"<hp:run charPrIDRef="0"><hp:ctrl><hp:footNote number="{no}" suffixChar="41" instId="{no}"><hp:subList id="" textDirection="HORIZONTAL" lineWrap="BREAK" vertAlign="TOP" linkListIDRef="0" linkListNextIDRef="0" textWidth="0" textHeight="0" hasTextRef="0" hasNumRef="0"><hp:p id="0" paraPrIDRef="6" styleIDRef="6" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="8"><hp:ctrl><hp:autoNum num="{no}" numType="FOOTNOTE"><hp:autoNumFormat type="DIGIT" userChar="" prefixChar="" suffixChar=")" supscript="0"/></hp:autoNum></hp:ctrl><hp:t> </hp:t></hp:run>"#
    ));
    for r in runs {
        let ch = 8 + usize::from(r.bold) + 2 * usize::from(r.italic);
        out.push_str(&format!(r#"<hp:run charPrIDRef="{ch}"><hp:t>{}</hp:t></hp:run>"#, x(&r.text)));
    }
    out.push_str("</hp:p></hp:subList></hp:footNote></hp:ctrl></hp:run>");
}

/// 문단 하나. `style` 은 `STYLES` 의 번호이고, 서식 없는 묶음은 그 스타일의 글자 모양을 쓴다. `notes` 는 지금까지 나온 각주 수다.
fn para(style: usize, fresh: bool, runs: &[Run], notes: &mut usize, out: &mut String) {
    let (_, _, para, base) = STYLES[style];
    let first = out.is_empty();
    out.push_str(&format!(
        r#"<hp:p id="0" paraPrIDRef="{para}" styleIDRef="{style}" pageBreak="{}" columnBreak="0" merged="0">"#,
        u8::from(fresh)
    ));
    if first {
        out.push_str(&format!(r#"<hp:run charPrIDRef="{base}">{SECTION}</hp:run>"#));
    }
    if runs.is_empty() {
        out.push_str(&format!(r#"<hp:run charPrIDRef="{base}"><hp:t/></hp:run>"#));
    }
    for r in runs {
        if let Some(text) = &r.note {
            *notes += 1;
            note(*notes, text, out);
            continue;
        }
        let ch = if style == 0 { usize::from(r.bold) + 2 * usize::from(r.italic) } else { base };
        out.push_str(&format!(r#"<hp:run charPrIDRef="{ch}"><hp:t>{}</hp:t></hp:run>"#, x(&r.text)));
    }
    out.push_str("</hp:p>");
}

fn section(blocks: &[Block]) -> String {
    let text = |t: &str| vec![Run { text: t.to_owned(), bold: false, italic: false, note: None }];
    let (mut body, mut notes) = (String::new(), 0);
    let n = &mut notes;
    for b in blocks {
        match b {
            Block::Title(t) => para(1, false, &text(t), n, &mut body),
            Block::Heading { level, text: t, fresh } => para(1 + usize::from(*level), *fresh, &text(t), n, &mut body),
            Block::Para(runs) => para(0, false, runs, n, &mut body),
            Block::Blank { lines } if *lines >= 2 => para(0, false, &[], n, &mut body),
            Block::Blank { .. } => {}
            Block::Break => para(5, false, &text("* * *"), n, &mut body),
        }
    }
    if body.is_empty() {
        para(0, false, &[], n, &mut body);
    }
    format!("{XML}<hs:sec {NS}>{body}</hs:sec>")
}

fn content(title: &str) -> String {
    format!(
        r#"{XML}<opf:package {NS} version="" unique-identifier="" id=""><opf:metadata><opf:title>{}</opf:title><opf:language>ko</opf:language></opf:metadata><opf:manifest><opf:item id="header" href="Contents/header.xml" media-type="application/xml"/><opf:item id="section0" href="Contents/section0.xml" media-type="application/xml"/><opf:item id="settings" href="settings.xml" media-type="application/xml"/></opf:manifest><opf:spine><opf:itemref idref="header" linear="yes"/><opf:itemref idref="section0" linear="yes"/></opf:spine></opf:package>"#,
        x(title)
    )
}

/// 미리 보기 글. 앞쪽 글자만 싣는다.
fn preview(blocks: &[Block]) -> String {
    let mut out = String::new();
    for b in blocks {
        let line = match b {
            Block::Title(t) | Block::Heading { text: t, .. } => t.clone(),
            Block::Para(runs) => plain(runs),
            Block::Blank { .. } | Block::Break => continue,
        };
        out.push_str(&line);
        out.push_str("\r\n");
        if out.chars().count() > 1000 {
            break;
        }
    }
    out.chars().take(1024).collect()
}

pub fn write(title: &str, blocks: &[Block]) -> Result<Vec<u8>, String> {
    let (head, sec, hpf, prv) = (header(), section(blocks), content(title), preview(blocks));
    zip(&[
        ("mimetype", b"application/hwp+zip", false),
        ("version.xml", VERSION.as_bytes(), true),
        ("Contents/header.xml", head.as_bytes(), true),
        ("Contents/section0.xml", sec.as_bytes(), true),
        ("Preview/PrvText.txt", prv.as_bytes(), true),
        ("settings.xml", SETTINGS.as_bytes(), true),
        ("META-INF/container.rdf", RDF.as_bytes(), true),
        ("Contents/content.hpf", hpf.as_bytes(), true),
        ("META-INF/container.xml", CONTAINER.as_bytes(), true),
        ("META-INF/manifest.xml", MANIFEST.as_bytes(), true),
    ])
}
