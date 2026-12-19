//! PDF. 글꼴은 나눔명조(보통·굵게)를 실행 파일에 넣어 두고, 쓰인 글자만 잘라 PDF 에 싣는다. 그래서 글꼴이 없는 기기에서도 한글이 그대로 보인다.
//!
//! 줄 나눔은 여기서 한다. 한글·한자는 글자 사이 어디서나, 로마자는 낱말 사이에서만 나눈다. 닫는 문장 부호는 줄 머리에 오지 않고
//! 여는 부호는 줄 끝에 남지 않는다. 기울임은 글꼴에 없어 글자를 기울여 그린다. 글꼴에 없는 글자(그림 글자 등)는 빈 네모로 나온다.
//! 쪽은 A4 이고 아래 가운데에 쪽 번호가 있다. 제목 줄은 PDF 책갈피로도 들어간다.
//! 각주는 본문에 작은 윗번호를 두고 글은 장 끝(다음 1단계 제목 앞, 없으면 맨 끝)에 미주로 모은다.
//! ponytail: 쪽 아래 각주가 아니다. 쪽마다 각주 자리를 떼어 두는 줄 나눔이 필요해지면 `Layout` 에 쪽별 각주 높이를 더한다.

use std::collections::HashMap;

use krilla::Document;
use krilla::destination::XyzDestination;
use krilla::geom::{Point, Transform};
use krilla::metadata::Metadata;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};
use skrifa::instance::{LocationRef, Size};
use skrifa::raw::TableProvider;
use skrifa::{FontRef, MetadataProvider};

use crate::text::{Block, Run};

static REGULAR: &[u8] = include_bytes!("../fonts/NanumMyeongjo.ttf");
static BOLD: &[u8] = include_bytes!("../fonts/NanumMyeongjoBold.ttf");

const PAGE: (f32, f32) = (595.28, 841.89);
const SIDE: f32 = 72.0;
const TOP: f32 = 80.0;
const BOTTOM: f32 = 84.0;
/// 본문 크기와 줄 높이.
const BODY: f32 = 10.5;
const LEAD: f32 = 1.75;
/// 글자 윗선에서 밑선까지. 글꼴 값 대신 고정값을 써서 보통·굵게가 섞인 줄도 밑선이 같다.
const ASCENT: f32 = 0.84;
/// 기울임의 기울기.
const SLANT: f32 = 0.2;
/// 각주 윗번호: 본문에 견준 크기와 밑선에서 올리는 높이.
const SUP: f32 = 0.6;
const RISE: f32 = 0.38;

/// 글자 하나의 글리프와 폭(em).
struct Face {
    font: Font,
    seen: HashMap<char, (u32, f32)>,
    map: skrifa::charmap::Charmap<'static>,
    widths: skrifa::metrics::GlyphMetrics<'static>,
    upem: f32,
}

impl Face {
    fn new(data: &'static [u8]) -> Result<Face, String> {
        let bad = || "PDF 글꼴을 읽지 못했어요".to_owned();
        let raw = FontRef::new(data).map_err(|_| bad())?;
        let upem = f32::from(raw.head().map_err(|_| bad())?.units_per_em());
        Ok(Face {
            font: Font::new(data.into(), 0).ok_or_else(bad)?,
            seen: HashMap::new(),
            map: raw.charmap(),
            widths: raw.glyph_metrics(Size::unscaled(), LocationRef::default()),
            upem,
        })
    }

    fn glyph(&mut self, c: char) -> (u32, f32) {
        if let Some(g) = self.seen.get(&c) {
            return *g;
        }
        let id = self.map.map(c).unwrap_or_default();
        let g = (id.to_u32(), self.widths.advance_width(id).unwrap_or(self.upem) / self.upem);
        self.seen.insert(c, g);
        g
    }
}

#[derive(Clone, Copy)]
struct Glyph {
    c: char,
    id: u32,
    /// 폭(pt). 양쪽 맞춤이 늘린다.
    w: f32,
    bold: bool,
    italic: bool,
    /// 각주 윗번호. 작게, 올려 그리고 앞 글자와 떨어지지 않는다.
    sup: bool,
}

/// 폭이 없고 글리프도 없는 글자. 그리지 않는다.
fn unseen(c: char) -> bool {
    c.is_control() || matches!(c as u32, 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x2069 | 0xFE00..=0xFE0F | 0xFEFF | 0xE0100..=0xE01EF)
}

/// 글자 사이 어디서나 줄을 나눠도 되는 글자(한글, 한자, 가나, 전각 부호).
fn wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF)
}

/// 줄 머리에 오면 안 되는 글자.
fn no_start(c: char) -> bool {
    ".,!?:;)]}\"'”’」』》〉】〕…‥·、。，．！？：；）］｝～~%‰°—―-".contains(c)
}

/// 줄 끝에 남으면 안 되는 글자.
fn no_end(c: char) -> bool {
    "([{\"'“‘「『《〈【〔（［｛".contains(c)
}

/// `a` 와 `b` 사이에서 줄을 나눠도 되는가.
fn breakable(a: char, b: char) -> bool {
    if a == ' ' {
        return b != ' ';
    }
    (wide(a) || wide(b)) && b != ' ' && !no_start(b) && !no_end(a)
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
    Justify,
}

struct Style {
    size: f32,
    bold: bool,
    align: Align,
    indent: f32,
    before: f32,
    after: f32,
}

const fn head(size: f32, before: f32, after: f32) -> Style {
    Style { size, bold: true, align: Align::Left, indent: 0.0, before, after }
}

const P: Style = Style { size: BODY, bold: false, align: Align::Justify, indent: BODY, before: 0.0, after: 0.0 };
const TITLE: Style = Style { size: 22.0, bold: true, align: Align::Center, indent: 0.0, before: 0.0, after: 30.0 };
const HEADS: [Style; 3] = [head(16.0, 0.0, 20.0), head(13.0, 18.0, 9.0), head(BODY + 0.5, 12.0, 6.0)];
const BREAK: Style = Style { size: BODY, bold: false, align: Align::Center, indent: 0.0, before: BODY, after: BODY };
const NOTE: Style = Style { size: 9.0, bold: false, align: Align::Justify, indent: 0.0, before: 0.0, after: 0.0 };

/// 자리 잡은 줄 하나.
struct Line {
    x: f32,
    /// 밑선.
    y: f32,
    size: f32,
    glyphs: Vec<Glyph>,
}

#[derive(Default)]
struct Layout {
    pages: Vec<Vec<Line>>,
    /// 다음 줄의 윗선.
    y: f32,
    /// (단계, 글, 쪽, 윗선)
    marks: Vec<(u8, String, usize, f32)>,
    /// 지금까지 나온 각주 수와, 아직 미주로 내지 않은 각주 글.
    notes: usize,
    pending: Vec<Vec<Run>>,
}

impl Layout {
    fn fresh(&mut self) {
        self.pages.push(Vec::new());
        self.y = TOP;
    }

    fn empty(&self) -> bool {
        self.pages.last().is_none_or(Vec::is_empty)
    }

    /// 높이 `need` 가 이 쪽에 안 들어가면 새 쪽으로.
    fn room(&mut self, need: f32) {
        if self.pages.is_empty() || (self.y + need > PAGE.1 - BOTTOM && !self.empty()) {
            self.fresh();
        }
    }

    fn skip(&mut self, h: f32) {
        if !self.empty() {
            self.y += h;
        }
    }
}

/// 묶음을 글리프로. 탭은 공백이고 보이지 않는 글자는 뺀다. 각주 자리는 윗번호가 되고 `notes` 가 하나 는다.
fn glyphs(runs: &[Run], style: &Style, faces: &mut [Face; 2], notes: &mut usize) -> Vec<Glyph> {
    let mut out = Vec::new();
    for r in runs {
        if r.note.is_some() {
            *notes += 1;
            for c in notes.to_string().chars() {
                let (id, em) = faces[0].glyph(c);
                out.push(Glyph { c, id, w: em * style.size * SUP, bold: false, italic: false, sup: true });
            }
            continue;
        }
        let bold = r.bold || style.bold;
        for c in r.text.chars().map(|c| if c == '\t' || c == '\u{a0}' { ' ' } else { c }).filter(|c| !unseen(*c)) {
            let (id, em) = faces[usize::from(bold)].glyph(c);
            out.push(Glyph { c, id, w: em * style.size, bold, italic: r.italic, sup: false });
        }
    }
    out
}

/// 글리프를 폭에 맞춰 줄로. 줄 끝 공백은 떼고, 나눌 자리가 없으면 넘친 글자 앞에서 끊는다.
fn wrap(all: &[Glyph], width: f32, indent: f32) -> Vec<Vec<Glyph>> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < all.len() {
        let avail = width - if lines.is_empty() { indent } else { 0.0 };
        let (mut w, mut end, mut cut) = (0.0, start, None);
        while end < all.len() {
            w += all[end].w;
            // 줄 끝에 매달린 공백은 폭으로 치지 않는다
            if w > avail && all[end].c != ' ' && end > start {
                break;
            }
            end += 1;
            if end < all.len() && !all[end].sup && breakable(all[end - 1].c, all[end].c) {
                cut = Some(end);
            }
        }
        let stop = if end == all.len() { end } else { cut.unwrap_or(end) };
        let mut line = all[start..stop].to_vec();
        while line.last().is_some_and(|g| g.c == ' ') {
            line.pop();
        }
        lines.push(line);
        start = stop;
        while start < all.len() && all[start].c == ' ' {
            start += 1;
        }
    }
    lines
}

/// 남는 폭을 줄 안에 나눠 준다. 공백이 있으면 공백부터(글자 크기의 0.6 배까지), 남으면 글자 사이에 고르게 준다.
/// 너무 벌어질 줄은 그대로 둔다.
fn justify(line: &mut [Glyph], slack: f32, size: f32) {
    let gaps = line.len().saturating_sub(1);
    if slack <= 0.0 || gaps == 0 {
        return;
    }
    let spaces = line[..gaps].iter().filter(|g| g.c == ' ').count();
    let per_space = if spaces > 0 { (slack / spaces as f32).min(size * 0.6) } else { 0.0 };
    let rest = (slack - per_space * spaces as f32) / gaps as f32;
    let rest = if rest <= size * 0.12 { rest } else { 0.0 };
    for g in &mut line[..gaps] {
        g.w += rest + if g.c == ' ' { per_space } else { 0.0 };
    }
}

fn place(lay: &mut Layout, runs: &[Run], style: &Style, faces: &mut [Face; 2]) {
    let width = PAGE.0 - 2.0 * SIDE;
    let lead = style.size * LEAD;
    let mut lines = wrap(&glyphs(runs, style, faces, &mut lay.notes), width, style.indent);
    let last = lines.len().saturating_sub(1);
    lay.skip(style.before);
    for (n, line) in lines.iter_mut().enumerate() {
        lay.room(lead);
        let indent = if n == 0 { style.indent } else { 0.0 };
        let used: f32 = line.iter().map(|g| g.w).sum();
        if style.align == Align::Justify && n != last {
            justify(line, width - indent - used, style.size);
        }
        let x = SIDE + indent + if style.align == Align::Center { (width - used) / 2.0 } else { 0.0 };
        let y = lay.y + (lead - style.size) / 2.0 + style.size * ASCENT;
        if let Some(page) = lay.pages.last_mut() {
            page.push(Line { x, y, size: style.size, glyphs: std::mem::take(line) });
        }
        lay.y += lead;
    }
    lay.y += style.after;
}

/// 밀린 각주를 미주로 낸다. 한 줄을 비우고 `번호) 글` 한 문단씩.
fn endnotes(lay: &mut Layout, faces: &mut [Face; 2]) {
    let pending = std::mem::take(&mut lay.pending);
    if pending.is_empty() {
        return;
    }
    lay.skip(BODY * LEAD);
    let first = lay.notes - pending.len() + 1;
    for (n, note) in pending.into_iter().enumerate() {
        let mut runs = vec![Run { text: format!("{}) ", first + n), bold: false, italic: false, note: None }];
        runs.extend(note);
        place(lay, &runs, &NOTE, faces);
    }
}

fn layout(blocks: &[Block], faces: &mut [Face; 2]) -> Layout {
    let text = |t: &str| vec![Run { text: t.to_owned(), bold: false, italic: false, note: None }];
    let mut lay = Layout::default();
    lay.fresh();
    for b in blocks {
        match b {
            Block::Title(t) => place(&mut lay, &text(t), &TITLE, faces),
            Block::Heading { level, text: t, fresh } => {
                let style = &HEADS[usize::from(*level).clamp(1, 3) - 1];
                if *level == 1 {
                    endnotes(&mut lay, faces);
                }
                if *fresh && !lay.empty() {
                    lay.fresh();
                }
                // 제목만 쪽 끝에 남지 않게 본문 두 줄 자리까지 본다
                lay.room(style.before + style.size * LEAD + style.after + 2.0 * BODY * LEAD);
                let top = lay.y + if lay.empty() { 0.0 } else { style.before };
                lay.marks.push((*level, t.clone(), lay.pages.len() - 1, top));
                place(&mut lay, &text(t), style, faces);
            }
            Block::Para(runs) => {
                place(&mut lay, runs, &P, faces);
                lay.pending.extend(runs.iter().filter_map(|r| r.note.clone()));
            }
            Block::Blank { lines } if *lines >= 2 => lay.skip(BODY * LEAD),
            Block::Blank { .. } => {}
            Block::Break => place(&mut lay, &text("* * *"), &BREAK, faces),
        }
    }
    endnotes(&mut lay, faces);
    lay
}

/// 책갈피 나무. 단계가 깊어지면 앞 제목의 아래로 들어간다.
fn outline(marks: &[(u8, String, usize, f32)]) -> Outline {
    fn nest(marks: &[(u8, String, usize, f32)], at: &mut usize, level: u8) -> Vec<OutlineNode> {
        let mut out = Vec::new();
        while let Some((l, text, page, y)) = marks.get(*at) {
            if *l < level {
                break;
            }
            *at += 1;
            let mut node = OutlineNode::new(text.clone(), XyzDestination::new(*page, Point::from_xy(0.0, (*y - 12.0).max(0.0))));
            for kid in nest(marks, at, *l + 1) {
                node.push_child(kid);
            }
            out.push(node);
        }
        out
    }
    let mut o = Outline::new();
    for node in nest(marks, &mut 0, 0) {
        o.push_child(node);
    }
    o
}

/// 서식이 같은 글리프 묶음을 밑선 (x, y) 에서부터 그린다. 글자도 같이 실어 PDF 에서 글을 긁어 갈 수 있다.
fn show(surface: &mut Surface<'_>, faces: &[Face; 2], x: f32, y: f32, size: f32, part: &[Glyph]) {
    let (size, y) = if part[0].sup { (size * SUP, y - size * RISE) } else { (size, y) };
    let mut said = String::new();
    let glyphs: Vec<KrillaGlyph> = part
        .iter()
        .map(|g| {
            let from = said.len();
            said.push(g.c);
            KrillaGlyph {
                glyph_id: GlyphId::new(g.id),
                text_range: from..said.len(),
                x_advance: g.w / size,
                x_offset: 0.0,
                y_offset: 0.0,
                y_advance: 0.0,
                location: None,
            }
        })
        .collect();
    let font = faces[usize::from(part[0].bold)].font.clone();
    if part[0].italic {
        surface.push_transform(&Transform::from_row(1.0, 0.0, -SLANT, 1.0, x, y));
        surface.draw_glyphs(Point::from_xy(0.0, 0.0), &glyphs, font, &said, size, false);
        surface.pop();
    } else {
        surface.draw_glyphs(Point::from_xy(x, y), &glyphs, font, &said, size, false);
    }
}

pub fn write(title: &str, blocks: &[Block]) -> Result<Vec<u8>, String> {
    let mut faces = [Face::new(REGULAR)?, Face::new(BOLD)?];
    let lay = layout(blocks, &mut faces);
    let mut doc = Document::new();
    let total = lay.pages.len();
    for (n, lines) in lay.pages.iter().enumerate() {
        let number: Vec<Glyph> = (n + 1)
            .to_string()
            .chars()
            .map(|c| {
                let (id, em) = faces[0].glyph(c);
                Glyph { c, id, w: em * 9.0, bold: false, italic: false, sup: false }
            })
            .collect();
        let settings = PageSettings::from_wh(PAGE.0, PAGE.1).ok_or("PDF 쪽 크기가 잘못됐어요")?;
        let mut page = doc.start_page_with(settings);
        let mut surface = page.surface();
        for line in lines {
            let mut x = line.x;
            for part in line.glyphs.chunk_by(|a, b| a.bold == b.bold && a.italic == b.italic && a.sup == b.sup) {
                show(&mut surface, &faces, x, line.y, line.size, part);
                x += part.iter().map(|g| g.w).sum::<f32>();
            }
        }
        if total > 1 {
            let w: f32 = number.iter().map(|g| g.w).sum();
            show(&mut surface, &faces, (PAGE.0 - w) / 2.0, PAGE.1 - BOTTOM / 2.0, 9.0, &number);
        }
        surface.finish();
        page.finish();
    }
    if !lay.marks.is_empty() {
        doc.set_outline(outline(&lay.marks));
    }
    doc.set_metadata(Metadata::new().title(title.to_owned()).language("ko".to_owned()));
    doc.finish().map_err(|e| format!("PDF 를 만들지 못했어요: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faces() -> [Face; 2] {
        [Face::new(REGULAR).unwrap(), Face::new(BOLD).unwrap()]
    }

    fn lines(text: &str, width: f32) -> Vec<String> {
        let runs = [Run { text: text.to_owned(), bold: false, italic: false, note: None }];
        wrap(&glyphs(&runs, &P, &mut faces(), &mut 0), width, 0.0).iter().map(|l| l.iter().map(|g| g.c).collect()).collect()
    }

    #[test]
    fn test_fonts_have_hangul_and_latin() {
        let mut f = faces();
        for face in &mut f {
            for c in ['가', '힣', 'A', 'z', '1', '「', '…', '"'] {
                assert_ne!(face.glyph(c).0, 0, "{c}");
            }
            // 한글은 전각이다
            assert!((face.glyph('한').1 - 1.0).abs() < 0.1);
        }
    }

    #[test]
    fn test_wrap_breaks_hangul_anywhere_but_keeps_latin_words() {
        // 한글 열 글자 폭이면 한글은 글자에서, 로마자는 낱말 앞에서 끊는다
        let got = lines("가나다라마바사아자차카타파하", BODY * 10.2);
        assert_eq!(got, ["가나다라마바사아자차", "카타파하"]);
        let got = lines("가나다라마 wonderful 바", BODY * 8.0);
        assert_eq!(got, ["가나다라마", "wonderful 바"]);
    }

    #[test]
    fn test_wrap_keeps_marks_off_line_ends() {
        // 닫는 부호는 줄 머리에 오지 않고 여는 부호는 줄 끝에 남지 않는다
        for line in lines("가나다라마바사아자. 「카타파하」 가나다라마바사, 아자차카타파하!", BODY * 9.6) {
            let (first, last) = (line.chars().next().unwrap(), line.chars().last().unwrap());
            assert!(!no_start(first), "{line}");
            assert!(!no_end(last), "{line}");
        }
    }

    #[test]
    fn test_layout_starts_fresh_headings_on_a_new_page() {
        let text = |t: &str| Block::Para(vec![Run { text: t.to_owned(), bold: false, italic: false, note: None }]);
        let head = |t: &str, fresh| Block::Heading { level: 1, text: t.to_owned(), fresh };
        let blocks = [Block::Title("책".to_owned()), head("1화", false), text("가."), head("2화", true), text("나.")];
        let lay = layout(&blocks, &mut faces());
        assert_eq!(lay.pages.len(), 2);
        assert_eq!(lay.marks.iter().map(|m| (m.1.as_str(), m.2)).collect::<Vec<_>>(), [("1화", 0), ("2화", 1)]);
        // 긴 글은 쪽을 넘기고 아래 여백을 넘지 않는다
        let long = [text(&"가나다라마바사 ".repeat(4000))];
        let lay = layout(&long, &mut faces());
        assert!(lay.pages.len() > 5);
        assert!(lay.pages.iter().flatten().all(|l| l.y < PAGE.1 - BOTTOM && l.x >= SIDE));
        assert!(lay.pages.iter().flatten().all(|l| l.glyphs.iter().map(|g| g.w).sum::<f32>() <= PAGE.0 - 2.0 * SIDE + 0.01));
    }

    #[test]
    fn test_notes_get_a_raised_number_and_land_at_the_chapter_end() {
        let plain = |t: &str| Run { text: t.to_owned(), bold: false, italic: false, note: None };
        let noted = |t: &str, n: &str| Block::Para(vec![plain(t), Run { note: Some(vec![plain(n)]), ..plain("") }, plain(".")]);
        let head = |t: &str, fresh| Block::Heading { level: 1, text: t.to_owned(), fresh };
        let blocks = [head("1화", false), noted("달", "첫 풀이"), noted("해", "둘째 풀이"), head("2화", true), noted("별", "셋째 풀이")];
        let lay = layout(&blocks, &mut faces());
        let said = |page: usize| lay.pages[page].iter().map(|l| l.glyphs.iter().map(|g| g.c).collect::<String>()).collect::<Vec<_>>();
        assert_eq!(said(0), ["1화", "달1.", "해2.", "1) 첫 풀이", "2) 둘째 풀이"]);
        assert_eq!(said(1), ["2화", "별3.", "3) 셋째 풀이"]);
        // 윗번호만 작다
        let line = &lay.pages[0][1].glyphs;
        assert_eq!(line.iter().map(|g| g.sup).collect::<Vec<_>>(), [false, true, false]);
        assert!(line[1].w < faces()[0].glyph('1').1 * BODY);
        assert!(lay.pending.is_empty());
    }
}
