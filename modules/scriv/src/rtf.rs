//! RTF 와 마크다운 사이. 읽을 때 남기는 서식은 굵게와 기울임뿐이고, 버린 것은 이름별로 세어 돌려준다.
//! RTF 는 공개 규격(Microsoft RTF 1.9)대로 읽는다. 스크리브너가 본문에 끼워 넣는 표시(`\Scrv_annot` 등)는
//! 닫힌 샘플로 대조하지 못했다(확인 필요). 그래서 그 표시 낱말만 빼고 안의 글은 본문에 남긴다.

use std::collections::{BTreeMap, HashMap};

use encoding_rs::{Encoding, WINDOWS_1252};

/// 읽으면서 버린 것. 이름 → 횟수.
pub type Lost = BTreeMap<&'static str, usize>;

/// 글자를 내지 않는 묶음. 표와 머리말·꼬리말, 그림 데이터, 각주 글이다.
const SKIPPED: [&[u8]; 29] = [
    b"colortbl",
    b"stylesheet",
    b"info",
    b"pict",
    b"object",
    b"header",
    b"headerl",
    b"headerr",
    b"headerf",
    b"footer",
    b"footerl",
    b"footerr",
    b"footerf",
    b"footnote",
    b"annotation",
    b"atnid",
    b"atnauthor",
    b"fldinst",
    b"nonshppict",
    b"xe",
    b"tc",
    b"generator",
    b"themedata",
    b"colorschememapping",
    b"datastore",
    b"latentstyles",
    b"listtable",
    b"listoverridetable",
    b"rsidtbl",
];

fn codepage(n: i32) -> Option<&'static Encoding> {
    let label = match n {
        949 => "euc-kr".to_owned(),
        932 => "shift_jis".to_owned(),
        936 => "gbk".to_owned(),
        950 => "big5".to_owned(),
        10000 => "macintosh".to_owned(),
        65001 => "utf-8".to_owned(),
        _ => format!("windows-{n}"),
    };
    Encoding::for_label(label.as_bytes())
}

/// 글꼴표의 `\fcharsetN`.
fn charset(n: i32) -> Option<&'static Encoding> {
    codepage(match n {
        0 | 2 => 1252,
        77 => 10000,
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        _ => return None,
    })
}

#[derive(Clone)]
struct State {
    skip: bool,
    bold: bool,
    italic: bool,
    /// `\uN` 뒤에 건너뛸 대체 글자 수(`\ucN`).
    uc: usize,
    enc: &'static Encoding,
    in_fonts: bool,
    font: Option<i32>,
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
    st: State,
    stack: Vec<State>,
    doc_enc: &'static Encoding,
    fonts: HashMap<i32, &'static Encoding>,
    /// 아직 글자로 풀지 않은 바이트(`\'hh` 와 맨 글자).
    bytes: Vec<u8>,
    /// 아직 글자로 풀지 않은 `\uN`. 대리 쌍이 둘로 나뉘어 온다.
    units: Vec<u16>,
    skip_after_u: usize,
    /// 지금 문단의 (글, 굵게, 기울임).
    runs: Vec<(String, bool, bool)>,
    list: bool,
    paras: Vec<String>,
    lost: Lost,
}

/// 서식 표시는 공백 아닌 글자에 붙어야 마크다운이 알아본다. 앞뒤 공백은 표시 밖에 둔다.
fn marked(text: &str, bold: bool, italic: bool) -> String {
    let core = text.trim();
    if core.is_empty() || !(bold || italic) {
        return text.to_owned();
    }
    let mark = match (bold, italic) {
        (true, true) => "***",
        (true, false) => "**",
        _ => "*",
    };
    let lead = &text[..text.len() - text.trim_start().len()];
    let tail = &text[text.trim_end().len()..];
    format!("{lead}{mark}{core}{mark}{tail}")
}

impl Reader<'_> {
    fn lose(&mut self, what: &'static str) {
        *self.lost.entry(what).or_default() += 1;
    }

    /// 모아 둔 바이트와 `\uN` 을 글자로 풀어 지금 문단에 붙인다.
    fn flush(&mut self) {
        let mut text = String::new();
        if !self.bytes.is_empty() {
            let bytes = std::mem::take(&mut self.bytes);
            let (s, _, bad) = self.st.enc.decode(&bytes);
            if bad {
                self.lose("풀지 못한 글자");
            }
            text.push_str(&s);
        }
        if !self.units.is_empty() {
            text.extend(char::decode_utf16(self.units.drain(..)).map(|c| c.unwrap_or('\u{fffd}')));
        }
        if text.is_empty() {
            return;
        }
        match self.runs.last_mut() {
            Some((t, b, i)) if (*b, *i) == (self.st.bold, self.st.italic) => t.push_str(&text),
            _ => self.runs.push((text, self.st.bold, self.st.italic)),
        }
    }

    fn put(&mut self, s: &str) {
        if !self.st.skip {
            self.flush();
            let mut b = [0u16; 2];
            self.units.extend(s.chars().flat_map(|c| c.encode_utf16(&mut b).to_vec()));
        }
    }

    fn byte(&mut self, c: u8) {
        if self.skip_after_u > 0 {
            self.skip_after_u -= 1;
        } else if !self.st.skip {
            if !self.units.is_empty() {
                self.flush();
            }
            self.bytes.push(c);
        }
    }

    fn par(&mut self) {
        self.flush();
        let line: String = self.runs.drain(..).map(|(t, b, i)| marked(&t, b, i)).collect();
        let line = line.trim();
        if !line.is_empty() {
            self.paras.push(if self.list { format!("- {line}") } else { line.to_owned() });
        }
        self.list = false;
    }

    fn control(&mut self) {
        self.i += 1;
        let Some(&c) = self.b.get(self.i) else { return };
        if !c.is_ascii_alphabetic() {
            self.i += 1;
            match c {
                b'\'' => {
                    let hex = self.b.get(self.i..self.i + 2).and_then(|h| std::str::from_utf8(h).ok());
                    if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                        self.i += 2;
                        self.byte(v);
                    }
                }
                b'\\' | b'{' | b'}' => self.byte(c),
                b'~' => self.put("\u{a0}"),
                b'_' => self.put("-"),
                // 이 묶음은 모르면 건너뛰어도 되는 것이다
                b'*' => self.st.skip = true,
                b'\r' | b'\n' => self.par(),
                _ => {}
            }
            return;
        }
        let start = self.i;
        let more = |b: &[u8], i: usize, ok: fn(u8) -> bool| i + b[i..].iter().take_while(|c| ok(**c)).count();
        self.i = more(self.b, self.i, |c| c.is_ascii_alphabetic());
        // 스크리브너 표시는 낱말에 밑줄이 든다(\Scrv_annot, \end_Scrv_annot)
        let word = &self.b[start..self.i];
        if word == b"Scrv" || (word == b"end" && self.b[self.i..].starts_with(b"_Scrv")) {
            self.i = more(self.b, self.i, |c| c.is_ascii_alphabetic() || c == b'_');
        }
        let word = &self.b[start..self.i];
        let digits = more(self.b, self.i + usize::from(self.b.get(self.i) == Some(&b'-')), |c| c.is_ascii_digit());
        let n = std::str::from_utf8(&self.b[self.i..digits]).ok().and_then(|s| s.parse::<i32>().ok());
        if n.is_some() {
            self.i = digits;
        }
        if self.b.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
        self.word(word, n);
    }

    fn word(&mut self, w: &[u8], n: Option<i32>) {
        let on = n != Some(0);
        if w != b"u" {
            self.skip_after_u = 0;
        }
        if SKIPPED.contains(&w) {
            self.flush();
            match w {
                b"pict" if !self.st.skip => self.lose("그림"),
                b"footnote" => self.lose("각주"),
                b"annotation" => self.lose("주석"),
                _ => {}
            }
            self.st.skip = true;
            return;
        }
        match w {
            b"fonttbl" => {
                self.st.skip = true;
                self.st.in_fonts = true;
            }
            b"f" if self.st.in_fonts => self.st.font = n,
            b"fcharset" if self.st.in_fonts => {
                if let (Some(f), Some(enc)) = (self.st.font, n.and_then(charset)) {
                    self.fonts.insert(f, enc);
                }
            }
            b"f" => {
                self.flush();
                self.st.enc = n.and_then(|f| self.fonts.get(&f).copied()).unwrap_or(self.doc_enc);
            }
            b"ansicpg" => {
                self.doc_enc = n.and_then(codepage).unwrap_or(WINDOWS_1252);
                self.st.enc = self.doc_enc;
            }
            b"mac" => {
                self.doc_enc = encoding_rs::MACINTOSH;
                self.st.enc = self.doc_enc;
            }
            b"uc" => self.st.uc = n.unwrap_or(1).max(0) as usize,
            b"u" => {
                if !self.st.skip {
                    if !self.bytes.is_empty() {
                        self.flush();
                    }
                    // 32767 을 넘는 글자는 음수로 적힌다
                    self.units.push(n.unwrap_or(0) as u16);
                }
                self.skip_after_u = self.st.uc;
            }
            b"bin" => self.i = (self.i + n.unwrap_or(0).max(0) as usize).min(self.b.len()),
            b"b" | b"i" | b"plain" => {
                self.flush();
                match w {
                    b"b" => self.st.bold = on,
                    b"i" => self.st.italic = on,
                    _ => (self.st.bold, self.st.italic) = (false, false),
                }
            }
            b"par" | b"sect" | b"row" => self.par(),
            b"line" => self.put("\n"),
            b"tab" | b"cell" => self.put("\t"),
            b"emdash" => self.put("—"),
            b"endash" => self.put("–"),
            b"lquote" => self.put("‘"),
            b"rquote" => self.put("’"),
            b"ldblquote" => self.put("“"),
            b"rdblquote" => self.put("”"),
            b"bullet" => self.put("•"),
            // 목록 항목 앞의 글머리 글자 묶음. 글머리는 마크다운 표시로 바꾼다
            b"listtext" => {
                self.st.skip = true;
                self.list = true;
            }
            b"shppict" => self.lose("그림"),
            b"trowd" => self.lose("표"),
            b"field" => self.lose("링크"),
            b"ul" | b"uld" | b"uldb" | b"ulw" if on => self.lose("밑줄"),
            b"strike" | b"striked" if on => self.lose("취소선"),
            b"super" | b"sub" => self.lose("첨자"),
            b"qc" | b"qr" | b"qj" => self.lose("정렬"),
            b"highlight" | b"cb" if n.is_some_and(|v| v > 0) => self.lose("형광"),
            _ if w.starts_with(b"Scrv_") => self.lose("스크리브너 주석·각주 표시"),
            _ => {}
        }
    }
}

/// RTF 를 마크다운으로. 문단 사이는 빈 줄이다. RTF 가 아니면 글 그대로다.
pub fn to_markdown(raw: &[u8]) -> (String, Lost) {
    if !raw.starts_with(b"{\\rtf") {
        let (text, _, _) = encoding_rs::UTF_8.decode(raw);
        return (text.trim().to_owned(), Lost::new());
    }
    let st = State { skip: false, bold: false, italic: false, uc: 1, enc: WINDOWS_1252, in_fonts: false, font: None };
    let mut r = Reader {
        b: raw,
        i: 0,
        st,
        stack: Vec::new(),
        doc_enc: WINDOWS_1252,
        fonts: HashMap::new(),
        bytes: Vec::new(),
        units: Vec::new(),
        skip_after_u: 0,
        runs: Vec::new(),
        list: false,
        paras: Vec::new(),
        lost: Lost::new(),
    };
    while let Some(&c) = r.b.get(r.i) {
        match c {
            b'{' | b'}' => {
                r.flush();
                r.skip_after_u = 0;
                r.i += 1;
                if c == b'{' {
                    r.stack.push(r.st.clone());
                } else if let Some(st) = r.stack.pop() {
                    r.st = st;
                }
            }
            b'\\' => r.control(),
            b'\r' | b'\n' => r.i += 1,
            _ => {
                r.i += 1;
                r.byte(c);
            }
        }
    }
    r.par();
    (r.paras.join("\n\n"), r.lost)
}

/// 한 줄을 (글, 굵게, 기울임) 묶음으로. 별 1~3개가 열고 같은 수가 닫을 때만 서식으로 본다.
// ponytail: 서식 안의 서식(굵은 글 안의 기울임)은 보지 않는다. 필요해지면 마크다운 파서로 바꾼다
fn runs(line: &str) -> Vec<(String, bool, bool)> {
    let c: Vec<char> = line.chars().collect();
    let stars = |i: usize| c[i..].iter().take_while(|x| **x == '*').count();
    let (mut out, mut plain, mut i) = (Vec::new(), String::new(), 0);
    while i < c.len() {
        let n = if c[i] == '*' { stars(i) } else { 0 };
        let close = (1..=3)
            .contains(&n)
            .then(|| (i + n + 1..c.len()).find(|&j| c[j] == '*' && c[j - 1] != '*' && !c[j - 1].is_whitespace() && stars(j) == n))
            .flatten()
            .filter(|_| c.get(i + n).is_some_and(|x| !x.is_whitespace()));
        match close {
            Some(j) => {
                out.push((std::mem::take(&mut plain), false, false));
                out.push((c[i + n..j].iter().collect(), n >= 2, n != 2));
                i = j + n;
            }
            None => {
                plain.extend(&c[i..i + n.max(1)]);
                i += n.max(1);
            }
        }
    }
    out.push((plain, false, false));
    out.retain(|(t, _, _)| !t.is_empty());
    out
}

fn escaped(text: &str, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '\\' | '{' | '}' => out.extend(['\\', ch]),
            '\t' => out.push_str("\\tab "),
            ' '..='~' => out.push(ch),
            // 대체 글자 하나(?)를 붙인다. \uc 를 모르는 읽기 도구도 한 글자만 건너뛴다
            _ => ch.encode_utf16(&mut [0; 2]).iter().for_each(|u| out.push_str(&format!("\\u{}?", *u as i16))),
        }
    }
}

/// 마크다운을 RTF 로. 빈 줄이 아닌 줄 하나가 문단 하나다. 굵게와 기울임만 서식으로 옮기고 나머지 표시는 글자 그대로 둔다.
pub fn from_markdown(md: &str) -> String {
    let mut out = String::from("{\\rtf1\\ansi\\ansicpg1252\\deff0{\\fonttbl{\\f0\\fnil Helvetica;}}\\f0\\fs24\n");
    for line in md.lines().map(str::trim).filter(|l| !l.is_empty()) {
        out.push_str("\\pard ");
        for (text, bold, italic) in runs(line) {
            if bold || italic {
                out.push_str(match (bold, italic) {
                    (true, true) => "{\\b\\i ",
                    (true, false) => "{\\b ",
                    _ => "{\\i ",
                });
                escaped(&text, &mut out);
                out.push('}');
            } else {
                escaped(&text, &mut out);
            }
        }
        out.push_str("\\par\n");
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(rtf: &str) -> String {
        to_markdown(rtf.as_bytes()).0
    }

    #[test]
    fn paragraphs_and_inline_styles() {
        let rtf = r"{\rtf1\ansi\ansicpg1252\cocoartf2580
{\fonttbl\f0\fswiss\fcharset0 Helvetica;}
{\colortbl;\red255\green255\blue255;}
{\*\expandedcolortbl;;}
\pard\tx720\pardirnatural\partightenfactor0

\f0\fs24 \cf0 The train left.\
Nobody \b waved\b0 , not \i even once\i0 .\par
{\b\i Both} end}";
        assert_eq!(md(rtf), "The train left.\n\nNobody **waved**, not *even once*.\n\n***Both*** end");
    }

    #[test]
    fn korean_by_codepage_font_charset_and_unicode() {
        // 맥 텍스트 편집기가 한국어 시스템에서 쓰는 모양: 문서 코드페이지 949
        assert_eq!(md(r"{\rtf1\ansi\ansicpg949 \'be\'c8\'b3\'e7 A\'b0\'a1}"), "안녕 A가");
        // 문서는 1252 이고 글꼴이 한글 문자셋인 모양
        let by_font =
            r"{\rtf1\ansi\ansicpg1252{\fonttbl{\f0\fnil\fcharset0 Arial;}{\f1\fnil\fcharset129 Batang;}}\f0 caf\'e9 \f1 \'b0\'a1\f0 !}";
        assert_eq!(md(by_font), "café 가!");
        // \uN 뒤의 대체 글자는 \uc 수만큼 건너뛴다. 음수와 대리 쌍도 푼다
        assert_eq!(md(r"{\rtf1\ansi \u44032?\u-10179?\u-8704? {\uc0\u45208 \u45796}\uc2\u44032\'b0\'a1.}"), "가😀 나다가.");
    }

    #[test]
    fn dropped_things_are_counted_not_leaked() {
        let rtf = r"{\rtf1\ansi{\info{\title secret title}}\pard\qc\ul under\ulnone  {\pict\pngblip 89504e47}{\*\shppict{\pict 00}}\par
{\field{\*\fldinst{HYPERLINK x}}{\fldrslt link text}}\par
{\listtext\tab\'95\tab}first\par
body{\footnote note text}\par
\trowd a\cell b\cell\row
\Scrv_annot inner\end_Scrv_annot  tail}";
        let (text, lost) = to_markdown(rtf.as_bytes());
        assert_eq!(text, "under\n\nlink text\n\n- first\n\nbody\n\na\tb\n\ninner tail");
        // 여는 표시와 닫는 표시 한 쌍이 주석 하나다
        let want: Lost =
            [("그림", 2), ("링크", 1), ("밑줄", 1), ("각주", 1), ("정렬", 1), ("표", 1), ("스크리브너 주석·각주 표시", 1)].into();
        assert_eq!(lost, want);
    }

    #[test]
    fn plain_text_passes_through() {
        assert_eq!(to_markdown("그냥 글\n".as_bytes()), ("그냥 글".to_owned(), Lost::new()));
    }

    #[test]
    fn markdown_round_trip() {
        let text =
            "기차가 **떠났다**. {중괄호}와 \\역슬래시\n\n*아무도* 손을 ***흔들지*** 않았다 😀\n\n별 * 하나와 2 * 3 * 4 는 글자다\n\n* * *";
        let rtf = from_markdown(text);
        assert!(rtf.is_ascii() && rtf.starts_with("{\\rtf1"), "{rtf}");
        assert_eq!(md(&rtf), text);
        // 줄 하나가 문단 하나다. 한 줄 바꿈은 문단 바꿈이 된다
        assert_eq!(md(&from_markdown("가\n나")), "가\n\n나");
    }
}
