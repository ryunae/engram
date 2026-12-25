//! 본문 마크다운을 HTML 로 바꾼다(mdhtml). 화면(`engram-statuspage`)과 공유 서버(`engram-share`)가 함께 쓴다. DB 없이 돈다.
//!
//! 입력 글자는 모두 `e` 를 한 번 지나고, 태그와 속성은 이 파일의 고정 글자에서만 나온다.
//!
//! 정규식 대신 손으로 쓴 판별기다. 함수마다 옮긴 정규식을 적어 둔다. 모든 규칙이 한 시작점에서 후보가 하나뿐이라
//! 되돌아갈 일이 없고, 왼쪽부터 대안 순서로 본다.

use engram_core::{nfc, py};
use indexmap::IndexMap;

pub mod hilite;
pub mod mathml;

pub type Wiki<'a> = Option<&'a IndexMap<String, String>>;

/// `html.escape`. 화면 크레이트의 `v::e` 도 이것이다.
pub fn e(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            c => out.push(c),
        }
    }
    out
}

const MAX_QUOTE: usize = 4;
const MAX_LIST: usize = 8;
/// 문단 줄의 들여쓰기 단계. 앞 공백 두 칸이 한 단계고 여기까지만 센다.
const MAX_INDENT: usize = 6;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Blank,
    Fence,
    Heading,
    Rule,
    Quote,
    Task,
    Bullet,
    Ordered,
    Row,
    Math,
    Text,
}

/// `LINE.match` 의 결과. 변형이 `m.lastgroup` 이고 칸이 이름 붙은 묶음이다.
#[derive(Clone, Copy)]
enum Line<'a> {
    Blank,
    Fence {
        ch: char,
        len: usize,
        info: &'a str,
    },
    Heading {
        hashes: usize,
        text: Option<&'a str>,
    },
    Rule,
    Quote(&'a str),
    Task {
        mark: char,
        text: Option<&'a str>,
    },
    Bullet(Option<&'a str>),
    Ordered {
        num: u32,
        text: Option<&'a str>,
    },
    Row,
    /// `$$` 만 있는 줄(`None`)이거나 한 줄 수식 `$$…$$`(안쪽 글).
    Math(Option<&'a str>),
    Text,
}

impl Line<'_> {
    fn kind(self) -> Kind {
        match self {
            Line::Blank => Kind::Blank,
            Line::Fence { .. } => Kind::Fence,
            Line::Heading { .. } => Kind::Heading,
            Line::Rule => Kind::Rule,
            Line::Quote(_) => Kind::Quote,
            Line::Task { .. } => Kind::Task,
            Line::Bullet(_) => Kind::Bullet,
            Line::Ordered { .. } => Kind::Ordered,
            Line::Row => Kind::Row,
            Line::Math(_) => Kind::Math,
            Line::Text => Kind::Text,
        }
    }
}

fn is_item(kind: Kind) -> bool {
    matches!(kind, Kind::Task | Kind::Bullet | Kind::Ordered)
}

fn is_tab(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// `(?:[ \t](.*))?$` 자리. 끝이면 `Some(None)`, 맞지 않으면 `None`.
fn tail(rest: &str) -> Option<Option<&str>> {
    match rest.chars().next() {
        None => Some(None),
        Some(c) if is_tab(c) => Some(Some(&rest[1..])),
        Some(_) => None,
    }
}

/// `LINE`. 줄에는 `\n` 이 없어서 `$` 는 끝이고 `.*` 는 나머지 전부다.
fn match_line(b: &str) -> Line<'_> {
    let Some(first) = b.chars().next() else { return Line::Blank };
    // (?P<fch>`{3,}(?=[^`]*$)|~{3,})(?P<info>.*)
    if first == '`' || first == '~' {
        let len = b.len() - b.trim_start_matches(first).len();
        let info = &b[len..];
        if len >= 3 && (first == '~' || !info.contains('`')) {
            return Line::Fence { ch: first, len, info };
        }
    }
    // (?P<hashes>#{1,6})(?:[ \t](?P<htext>.*))?$
    if first == '#' {
        let rest = b.trim_start_matches('#');
        let hashes = b.len() - rest.len();
        if hashes <= 6
            && let Some(text) = tail(rest)
        {
            return Line::Heading { hashes, text };
        }
    }
    // 같은 글자 셋 이상과 공백만 있는 줄
    if matches!(first, '-' | '*' | '_') && b.chars().all(|c| c == first || is_tab(c)) && b.chars().filter(|&c| c == first).count() >= 3 {
        return Line::Rule;
    }
    if let Some(text) = b.strip_prefix('>') {
        return Line::Quote(text);
    }
    if matches!(first, '-' | '*' | '+') {
        let rest = &b[1..];
        // [-*+][ \t]+\[(?P<mark>[ xX])\](?:[ \t](?P<ttext>.*))?$
        let after = rest.trim_start_matches(is_tab);
        if after.len() < rest.len()
            && let [b'[', mark @ (b' ' | b'x' | b'X'), b']', ..] = after.as_bytes()
            && let Some(text) = tail(&after[3..])
        {
            return Line::Task { mark: *mark as char, text };
        }
        // [-*+](?:[ \t](?P<btext>.*))?$
        if let Some(text) = tail(rest) {
            return Line::Bullet(text);
        }
    }
    // (?P<num>[0-9]{1,9})[.)](?:[ \t](?P<otext>.*))?$
    let digits = b.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits)
        && matches!(b.as_bytes().get(digits), Some(b'.' | b')'))
        && let Some(text) = tail(&b[digits + 1..])
        && let Ok(num) = b[..digits].parse()
    {
        return Line::Ordered { num, text };
    }
    // \$\$[ \t]*$ | \$\$(?P<math>[^$]*[^$\s][^$]*)\$\$[ \t]*$
    if let Some(rest) = b.strip_prefix("$$") {
        let rest = rest.trim_end_matches(is_tab);
        if rest.is_empty() {
            return Line::Math(None);
        }
        if let Some(inner) = rest.strip_suffix("$$").filter(|x| !x.contains('$') && !py::strip(x).is_empty()) {
            return Line::Math(Some(inner));
        }
    }
    if b.contains('|') { Line::Row } else { Line::Text }
}

/// `str.expandtabs(4)` 의 길이.
fn tab_width(s: &str) -> usize {
    s.chars().fold(0, |col, c| if c == '\t' { col + 4 - col % 4 } else { col + 1 })
}

fn classify(line: &str, depth: usize) -> (Kind, usize, Line<'_>) {
    let body = line.trim_start_matches([' ', '\t']);
    let indent = tab_width(&line[..line.len() - body.len()]);
    let m = match_line(body);
    let block_only = matches!(m.kind(), Kind::Fence | Kind::Heading | Kind::Rule | Kind::Quote | Kind::Row | Kind::Math);
    let quote = matches!(m.kind(), Kind::Quote);
    let kind = if block_only && (indent > 3 || (quote && depth >= MAX_QUOTE)) { Kind::Text } else { m.kind() };
    (kind, indent, m)
}

/// `CELL.split(s)`. 앞 글자가 `\` 이면 나누지 않는다.
fn split_cells(s: &str) -> Vec<&str> {
    let (mut out, mut at, mut before) = (Vec::new(), 0, '\0');
    for (i, c) in s.char_indices() {
        if c == '|' && before != '\\' {
            out.push(&s[at..i]);
            at = i + 1;
        }
        before = c;
    }
    out.push(&s[at..]);
    out
}

fn cells(line: &str) -> Vec<String> {
    let s = py::strip(line);
    let s = s.strip_prefix('|').unwrap_or(s);
    let s = if s.ends_with('|') && !s.ends_with("\\|") { &s[..s.len() - 1] } else { s };
    split_cells(s).into_iter().map(|c| py::strip(c).to_owned()).collect()
}

/// `DELIM.fullmatch`: `:?-+:?`.
fn delim(c: &str) -> bool {
    let c = c.strip_prefix(':').unwrap_or(c);
    let c = c.strip_suffix(':').unwrap_or(c);
    !c.is_empty() && c.bytes().all(|b| b == b'-')
}

fn table_start(lines: &[String], i: usize, depth: usize) -> bool {
    let Some(next) = lines.get(i + 1) else { return false };
    if classify(next, depth).0 != Kind::Row {
        return false;
    }
    let row = cells(next);
    row.iter().all(|c| delim(c)) && row.len() == cells(&lines[i]).len()
}

#[derive(Clone, Copy)]
struct Fence {
    ch: char,
    len: usize,
    indent: usize,
}

fn closes(m: Line<'_>, fence: Fence) -> bool {
    matches!(m, Line::Fence { ch, len, info } if ch == fence.ch && len >= fence.len && py::strip(info).is_empty())
}

fn fence_in(line: &str) -> Option<(char, usize, &str)> {
    match match_line(py::strip(line)) {
        Line::Fence { ch, len, info } => Some((ch, len, info)),
        _ => None,
    }
}

fn code_line(line: &str, indent: usize) -> String {
    let (mut col, mut cut) = (0, 0);
    for c in line.chars() {
        col = if c == '\t' { col + 4 - col % 4 } else { col + 1 };
        if !is_tab(c) || col > indent {
            break;
        }
        cut += 1;
    }
    line[cut..].to_owned()
}

fn take_fence(lines: &[String], mut i: usize, fence: Fence) -> (Vec<String>, usize) {
    let mut body = Vec::new();
    while let Some(line) = lines.get(i) {
        let (kind, _, m) = classify(line, 0);
        i += 1;
        if kind == Kind::Fence && closes(m, fence) {
            break;
        }
        body.push(code_line(line, fence.indent));
    }
    (body, i)
}

fn take_item_fence(lines: &[String], mut i: usize, fence: Fence, limit: usize) -> (Vec<String>, usize) {
    let mut body = Vec::new();
    while let Some(line) = lines.get(i) {
        let (kind, at, m) = classify(line, 0);
        if closes(m, fence) {
            return (body, i + 1);
        }
        if kind != Kind::Blank && at <= limit {
            break;
        }
        body.push(code_line(line, fence.indent));
        i += 1;
    }
    while body.last().is_some_and(|l| py::strip(l).is_empty()) {
        body.pop();
    }
    (body, i)
}

fn open_fence(lines: &[String]) -> Option<Fence> {
    let found: Vec<Line<'_>> = lines.iter().map(|l| classify(l, 0)).filter(|c| c.0 == Kind::Fence).map(|c| c.2).collect();
    // 어림이다. 쪽 끝에서 울타리가 열린 채 잘리면 홀짝이 어긋날 수 있다.
    match found.first() {
        Some(Line::Fence { ch, len, info }) if found.len() % 2 == 1 && py::strip(info).is_empty() => {
            Some(Fence { ch: *ch, len: *len, indent: 0 })
        }
        _ => None,
    }
}

enum Part {
    Text(String),
    /// 언어 이름(`hilite::lang_of`, 없으면 빈 글)과 줄.
    Code(String, Vec<String>),
}

struct Item {
    indent: usize,
    tag: &'static str,
    start: Option<u32>,
    mark: Option<char>,
    /// 원문에서 이 항목이 시작하는 줄(0부터). 맨 바깥 목록에서만 원문 줄과 같다.
    line: usize,
    lines: Vec<Part>,
}

enum Block {
    /// 줄과, 줄마다의 들여쓰기 단계(맨 바깥 문단만 센다. 안쪽은 모두 0).
    Para(Vec<String>, Vec<usize>),
    Heading(usize, String),
    Rule,
    /// 언어 이름(`hilite::lang_of`, 없으면 빈 글)과 줄.
    Fence(String, Vec<String>),
    Quote(Vec<String>),
    List(Vec<Item>),
    Table(Vec<Vec<String>>),
    /// 따로 선 수식의 안쪽 글.
    Math(String),
}

fn take_heading(hashes: usize, text: Option<&str>) -> Block {
    let text = py::strip(text.unwrap_or(""));
    let bare = text.trim_end_matches('#');
    let cut = bare != text && (bare.is_empty() || bare.ends_with(is_tab));
    Block::Heading(hashes, if cut { py::strip_end(bare) } else { text }.to_owned())
}

fn take_quote(lines: &[String], mut i: usize, depth: usize) -> (Block, usize) {
    let mut body = Vec::new();
    while let Some(line) = lines.get(i) {
        let (kind, _, m) = classify(line, depth);
        let (Kind::Quote, Line::Quote(text)) = (kind, m) else { break };
        body.push(text.strip_prefix(' ').unwrap_or(text).to_owned());
        i += 1;
    }
    (Block::Quote(body), i)
}

fn list_item(indent: usize, m: Line<'_>, line: usize) -> Item {
    let (tag, start, mark, text) = match m {
        Line::Ordered { num, text } => ("ol", Some(num), None, text),
        Line::Task { mark, text } => ("ul", None, Some(mark), text),
        Line::Bullet(text) => ("ul", None, None, text),
        _ => ("ul", None, None, None),
    };
    Item { indent, tag, start, mark, line, lines: vec![Part::Text(py::strip(text.unwrap_or("")).to_owned())] }
}

fn in_text(it: &Item) -> bool {
    matches!(it.lines.last(), Some(Part::Text(last)) if !last.is_empty() || it.mark.is_some())
}

fn interrupts(item: &Item) -> bool {
    in_text(item) && matches!(item.start, None | Some(1))
}

type Stack = Vec<(usize, &'static str)>;

fn nest(stack: &mut Stack, it: &Item) -> (Vec<&'static str>, bool) {
    let mut closed = Vec::new();
    while let Some(&(indent, tag)) = stack.last() {
        if indent <= it.indent {
            break;
        }
        closed.push(tag);
        stack.pop();
    }
    let top = stack.last().copied();
    let sibling = top.is_some_and(|t| t.0 == it.indent || stack.len() == MAX_LIST);
    let same = sibling && top.is_some_and(|t| t.1 == it.tag);
    if sibling && !same {
        closed.extend(stack.pop().map(|t| t.1));
    }
    if !same {
        stack.push((it.indent, it.tag));
    }
    (closed, same)
}

fn take_list(lines: &[String], mut i: usize, depth: usize) -> (Block, usize) {
    let (mut items, mut stack, mut gap): (Vec<Item>, Stack, bool) = (Vec::new(), Vec::new(), false);
    while let Some(line) = lines.get(i) {
        let (mut kind, at, got) = classify(line, depth);
        let para = items.last().is_some_and(|last| !gap && in_text(last));
        if is_item(kind) {
            let item = list_item(at, got, i);
            if para && !interrupts(&item) && !nest(&mut stack.clone(), &item).1 {
                kind = Kind::Text;
            } else {
                nest(&mut stack, &item);
                items.push(item);
                gap = false;
            }
        }
        if !is_item(kind) {
            if kind == Kind::Blank {
                gap = true;
            } else if gap && items.last().is_some_and(|last| at > last.indent) && fence_in(line).is_some() {
                if let Some(last) = items.last_mut() {
                    last.lines.push(Part::Text(py::strip(line).to_owned()));
                }
                gap = false;
            } else if gap || !(at > 0 || (para && matches!(kind, Kind::Text | Kind::Row))) {
                break;
            } else if let Some(last) = items.last_mut() {
                last.lines.push(Part::Text(py::strip(line).to_owned()));
            }
        }
        i += 1;
        if !matches!(kind, Kind::Blank | Kind::Task)
            && let Some(last) = items.last_mut()
            && let Some(Part::Text(text)) = last.lines.last()
            && let Some((ch, len, info)) = fence_in(text)
        {
            let lang = hilite::lang_of(info);
            // line.find(text[:3]): 첫 세 글자가 곧 울타리 글자다
            let at = line.find(&ch.to_string().repeat(3)).unwrap_or(0);
            let fence = Fence { ch, len, indent: tab_width(&line[..at]) };
            let (body, next) = take_item_fence(lines, i, fence, last.indent);
            last.lines.pop();
            last.lines.push(Part::Code(lang, body));
            i = next;
        }
    }
    (Block::List(items), i)
}

/// `$$` 줄에서 시작한 수식. 닫는 `$$` 줄이 없으면 수식이 아니다(문단으로 둔다). `(안쪽 글, 다음 줄)`.
fn take_math(lines: &[String], i: usize, m: Line<'_>) -> Option<(String, usize)> {
    match m {
        Line::Math(Some(inner)) => Some((inner.to_owned(), i + 1)),
        Line::Math(None) => {
            let shut = lines[i + 1..].iter().position(|l| py::strip(l) == "$$")?;
            Some((lines[i + 1..i + 1 + shut].join("\n"), i + shut + 2))
        }
        _ => None,
    }
}

fn continues(lines: &[String], i: usize, depth: usize) -> bool {
    let (kind, indent, m) = classify(&lines[i], depth);
    if kind == Kind::Math {
        return take_math(lines, i, m).is_none();
    }
    if kind == Kind::Row {
        return !table_start(lines, i, depth);
    }
    kind == Kind::Text || (is_item(kind) && (indent > 3 || !interrupts(&list_item(indent, m, i))))
}

/// 문단 줄의 들여쓰기 단계. 앞 공백(탭은 4칸) 두 칸에 한 단계다. 한 칸은 세지 않는다.
/// 인용 안쪽은 `>` 뒤 공백을 쓰는 버릇이 저마다라 세지 않는다.
fn level(line: &str, depth: usize) -> usize {
    if depth > 0 {
        return 0;
    }
    let body = line.trim_start_matches(is_tab);
    (tab_width(&line[..line.len() - body.len()]) / 2).min(MAX_INDENT)
}

fn take_para(lines: &[String], mut i: usize, depth: usize) -> (Block, usize) {
    let (mut body, mut levels) = (vec![py::strip(&lines[i]).to_owned()], vec![level(&lines[i], depth)]);
    i += 1;
    while i < lines.len() && continues(lines, i, depth) {
        body.push(py::strip(&lines[i]).to_owned());
        levels.push(level(&lines[i], depth));
        i += 1;
    }
    (Block::Para(body, levels), i)
}

fn take_row(lines: &[String], i: usize, depth: usize) -> (Block, usize) {
    if !table_start(lines, i, depth) {
        return take_para(lines, i, depth);
    }
    let mut rows = vec![cells(&lines[i])];
    let mut i = i + 2;
    while i < lines.len() && classify(&lines[i], depth).0 == Kind::Row {
        rows.push(cells(&lines[i]));
        i += 1;
    }
    (Block::Table(rows), i)
}

/// `(블록, 끝까지 왔는가, 블록이 시작하는 줄)`.
fn group(lines: &[String], depth: usize, fence: Option<Fence>) -> Vec<(Block, bool, usize)> {
    let (mut out, mut i) = (Vec::new(), 0);
    if let Some(fence) = fence {
        let (body, next) = take_fence(lines, 0, fence);
        i = next;
        out.push((Block::Fence(String::new(), body), i == lines.len(), 0));
    }
    while i < lines.len() {
        let start = i;
        let (kind, indent, m) = classify(&lines[i], depth);
        let (block, next) = match (kind, m) {
            (Kind::Blank, _) => (None, i + 1),
            (Kind::Fence, Line::Fence { ch, len, info }) => {
                let (body, next) = take_fence(lines, i + 1, Fence { ch, len, indent });
                (Some(Block::Fence(hilite::lang_of(info), body)), next)
            }
            (Kind::Heading, Line::Heading { hashes, text }) => (Some(take_heading(hashes, text)), i + 1),
            (Kind::Rule, _) => (Some(Block::Rule), i + 1),
            (Kind::Quote, _) => wrap(take_quote(lines, i, depth)),
            (Kind::Task | Kind::Bullet | Kind::Ordered, _) => wrap(take_list(lines, i, depth)),
            (Kind::Row, _) => wrap(take_row(lines, i, depth)),
            (Kind::Math, m) if let Some((text, next)) = take_math(lines, i, m) => (Some(Block::Math(text)), next),
            _ => wrap(take_para(lines, i, depth)),
        };
        i = next;
        if let Some(block) = block {
            out.push((block, i == lines.len(), start));
        }
    }
    out
}

fn wrap(got: (Block, usize)) -> (Option<Block>, usize) {
    (Some(got.0), got.1)
}

fn text_of(t: &[char]) -> String {
    t.iter().collect()
}

fn esc(t: &[char]) -> String {
    e(&text_of(t))
}

/// 어디까지 `ok` 가 이어지는가.
fn run(t: &[char], mut i: usize, ok: impl Fn(char) -> bool) -> usize {
    while t.get(i).is_some_and(|&c| ok(c)) {
        i += 1;
    }
    i
}

fn has(t: &[char], i: usize, c: char) -> bool {
    t.get(i) == Some(&c)
}

fn is_word(c: char) -> bool {
    py::is_alnum(c) || c == '_'
}

/// `SAFE_URL` 앞머리: `https?://`, re.I | re.A 라 `ſ` 는 s 가 아니다.
fn ascii_scheme(u: &[char]) -> bool {
    let (http, rest) = u.split_at(u.len().min(4));
    let rest = match rest.first() {
        Some('s' | 'S') => &rest[1..],
        _ => rest,
    };
    http.iter().collect::<String>().eq_ignore_ascii_case("http") && rest.starts_with(&[':', '/', '/'])
}

/// `SAFE_URL.fullmatch`: `(?:https?://|/(?!/))[^\x00-\x20\x7f\\]*`.
fn allowed(u: &[char]) -> bool {
    (ascii_scheme(u) || (has(u, 0, '/') && !has(u, 1, '/'))) && !u.iter().any(|&c| matches!(c, '\0'..=' ' | '\x7f' | '\\'))
}

/// 맨 주소(링크 글이 주소 그대로인 것)의 보이는 글. `https://`·`www.`·끝 `/` 를 떼고, 40자를 넘으면 뒤를 `...` 로 줄인다(사이트 이름은 다 보인다).
/// 누르면 가는 곳(href)은 그대로다. 이 서버 안 주소(`/…`)는 줄이지 않는다.
fn short_url(u: &[char]) -> String {
    const MAX: usize = 40;
    const DOTS: usize = 3;
    if !ascii_scheme(u) {
        return esc(u);
    }
    let mut s = &u[u.iter().position(|&c| c == ':').map_or(0, |i| i + 3)..];
    if s.len() > 4 && text_of(&s[..4]).eq_ignore_ascii_case("www.") {
        s = &s[4..];
    }
    s = s.strip_suffix(&['/']).unwrap_or(s);
    if s.is_empty() {
        return esc(u);
    }
    let host = s.iter().position(|&c| matches!(c, '/' | '?' | '#')).unwrap_or(s.len());
    let keep = host.max(MAX - DOTS);
    if s.len() > MAX && keep < s.len() { esc(&s[..keep]) + "..." } else { esc(s) }
}

fn anchor(url: &[char], text: &str) -> String {
    let rel = if has(url, 0, '/') { "" } else { " rel=\"noopener noreferrer\"" };
    format!("<a href=\"{}\"{rel}>{text}</a>", esc(url))
}

/// `(?i:https?://)`. `s` 자리에는 `ſ` 도 맞는다. 끝 위치를 준다.
fn scheme(t: &[char], i: usize) -> Option<usize> {
    let word = t.get(i..i + 4)?;
    if !word.iter().zip("http".chars()).all(|(a, b)| a.eq_ignore_ascii_case(&b)) {
        return None;
    }
    let at = if matches!(t.get(i + 4), Some('s' | 'S' | '\u{17f}')) { i + 5 } else { i + 4 };
    t.get(at..at + 3).is_some_and(|s| s == [':', '/', '/']).then_some(at + 3)
}

/// `[^\x00-\x20<>\x7f-\U0010ffff]`.
fn url_ch(c: char) -> bool {
    matches!(c, '!'..='~') && c != '<' && c != '>'
}

fn dest_ch(c: char) -> bool {
    !matches!(c, '(' | ')') && !py::is_space(c)
}

fn not_bracket(c: char) -> bool {
    !matches!(c, '[' | ']' | '\n')
}

/// `DEST`: `[^()\s]*(?:\([^()\s]*\)[^()\s]*)?`.
fn dest(t: &[char], i: usize) -> usize {
    let a = run(t, i, dest_ch);
    if has(t, a, '(') {
        let b = run(t, a + 1, dest_ch);
        if has(t, b, ')') {
            return run(t, b + 1, dest_ch);
        }
    }
    a
}

/// `TITLE`: `(?:[ \t]+"[^"\n]*")?`.
fn title(t: &[char], i: usize) -> usize {
    let a = run(t, i, is_tab);
    if a > i && has(t, a, '"') {
        let b = run(t, a + 1, |c| c != '"' && c != '\n');
        if has(t, b, '"') {
            return b + 1;
        }
    }
    i
}

/// `DEST TITLE \)`. `(url 끝, 전체 끝)`.
fn target(t: &[char], i: usize) -> Option<(usize, usize)> {
    let url = dest(t, i);
    let end = title(t, url);
    has(t, end, ')').then_some((url, end + 1))
}

type Span = (usize, usize);

enum Tok {
    Esc,
    Code(Span),
    Embed,
    Wiki {
        target: Span,
        alias: Option<Span>,
    },
    Link {
        label: Span,
        url: Span,
    },
    Auto(Span),
    Broken,
    Bare,
    Strong(Span),
    Em(Span),
    Under(Span),
    Del(Span),
    Mark(Span),
    /// 각주 부름(`[^이름]`). 번호와 이 각주를 부른 몇 번째인가.
    Note(usize, usize),
    /// 수식의 안쪽 글과, 따로 선 줄(`$$`)인가.
    Math(Span, bool),
    /// 표 칸 안 줄바꿈(`<br>`).
    Br,
}

/// `` ``[^`\n]+``|`[^`\n]+` ``.
fn code(t: &[char], i: usize) -> Option<(Tok, usize)> {
    let not_tick = |c| c != '`' && c != '\n';
    if has(t, i + 1, '`') {
        let q = run(t, i + 2, not_tick);
        return (q > i + 2 && has(t, q, '`') && has(t, q + 1, '`')).then_some((Tok::Code((i + 2, q)), q + 2));
    }
    let q = run(t, i + 1, not_tick);
    (q > i + 1 && has(t, q, '`')).then_some((Tok::Code((i + 1, q)), q + 1))
}

/// `!\[\[[^\[\]\n]*\]\]|!\[[^\[\]\n]*\]\(DEST TITLE\)`.
fn embed(t: &[char], i: usize) -> Option<(Tok, usize)> {
    if !has(t, i + 1, '[') {
        return None;
    }
    if has(t, i + 2, '[') {
        let q = run(t, i + 3, not_bracket);
        return (has(t, q, ']') && has(t, q + 1, ']')).then_some((Tok::Embed, q + 2));
    }
    let q = run(t, i + 2, not_bracket);
    if !(has(t, q, ']') && has(t, q + 1, '(')) {
        return None;
    }
    target(t, q + 2).map(|(_, end)| (Tok::Embed, end))
}

/// `\[\[(?P<target>[^\[\]|\n]+)(?:\|(?P<alias>[^\[\]\n]+))?\]\]`.
/// 표 안에서는 별칭 앞 세로줄을 `\|` 로 적는다(`[[이름\|별칭]]`). 그 `\` 는 이름이 아니다(DB `core.body_refs` 와 같은 규칙).
fn wiki(t: &[char], i: usize) -> Option<(Tok, usize)> {
    let a = run(t, i + 2, |c| not_bracket(c) && c != '|');
    if a == i + 2 {
        return None;
    }
    let mut q = a;
    let mut alias = None;
    let mut name_end = a;
    if has(t, a, '|') {
        let b = run(t, a + 1, not_bracket);
        if b > a + 1 {
            alias = Some((a + 1, b));
            q = b;
            if t[a - 1] == '\\' {
                name_end = a - 1;
            }
        }
    }
    (has(t, q, ']') && has(t, q + 1, ']') && name_end > i + 2).then_some((Tok::Wiki { target: (i + 2, name_end), alias }, q + 2))
}

/// `[[이름#절]]` 의 이름(앞뒤 빈칸을 떼고 NFC). DB `core.ref_name` 과 같은 규칙이다.
pub fn wiki_key(aim: &str) -> String {
    nfc(py::strip(aim.split('#').next().unwrap_or("")))
}

/// 옵시디언 폴더 경로 링크(`[[자료/책장/이름]]`, `[[../업체/이름]]`)의 마지막 조각. 경로가 없으면 `None`.
/// DB `core.ref_leaf` 와 같은 규칙이다.
pub fn wiki_leaf(name: &str) -> Option<String> {
    let (_, leaf) = name.rsplit_once('/')?;
    let leaf = py::strip(leaf);
    (!leaf.is_empty()).then(|| leaf.to_owned())
}

/// `[[이름#절]]` 의 절을 제목 id 로. 절이 여럿(`#절#소절`)이면 마지막 것이다. 절이 없거나 비면 `None`.
pub fn heading_frag(aim: &str) -> Option<String> {
    let (_, rest) = aim.split_once('#')?;
    let id = heading_id(rest.rsplit('#').next().unwrap_or(""));
    (!id.is_empty()).then(|| if taken(&id) { format!("{id}-2") } else { id })
}

/// 화면이 이미 쓰는 id(쪽 틀·화면 JS·아이콘). 제목 id 가 이것과 같으면 `-2` 를 붙인다(`take_id`, `heading_frag`).
/// 화면에 고정 id 를 더하면 여기에도 넣는다.
const PAGE_IDS: &[&str] = &[
    "blank-days",
    "changes",
    "closed",
    "cm",
    "cmenu",
    "cv",
    "cvarrows",
    "cvboard",
    "cvdata",
    "cvfound",
    "cvghost",
    "cvhead",
    "cvhelp",
    "cvhelpbtn",
    "cvlib",
    "cvnames",
    "cvnew",
    "cvnewbox",
    "cvnewday",
    "cvnewto",
    "cvpane",
    "cvpaths",
    "cvq",
    "cvrows",
    "cvside",
    "cvtoast",
    "cvworld",
    "cvzf",
    "cvzi",
    "cvzo",
    "cvzv",
    "db",
    "dbact",
    "dbattn",
    "dbbar",
    "dbchain",
    "dbdata",
    "dbfind",
    "dbgraph",
    "dbhead",
    "dbkanban",
    "dbmore",
    "dbnewonly",
    "dbnow",
    "dbready",
    "dbside",
    "dbview",
    "done",
    "editor",
    "inbox",
    "inbox-closed",
    "ladd",
    "main",
    "peek",
    "pull",
    "undated",
    "undo",
    "wctx",
    "wfdone",
    "wipe",
    "wladd",
    "wmove-t",
    "wreq",
    "wup",
];

fn taken(id: &str) -> bool {
    PAGE_IDS.contains(&id) || id.starts_with("i-") || id.starts_with("ibody-")
}

/// 제목 글을 주소 끝(`#절`)에 쓸 id 로. 마크다운 표기를 떼고 빈칸 묶음은 `-` 하나, 주소와 속성에서 뜻이 있는 글자는 뺀다.
/// 같은 글이면 늘 같은 id 라서 다른 노트의 `[[노트#절]]` 도 이 규칙으로 주소를 만든다. 120자까지.
/// 맨 앞 이모지(노션에서 가져온 제목의 꾸밈, `lead_emoji`)는 뺀다. 그래서 `[[#개인 위생]]` 도 `[[#🧼 개인 위생]]` 도 「🧼 개인 위생」으로 간다.
/// 이모지뿐인 제목은 그대로 둔다. 화면 JS(`assets/edit.js`)가 이모지가 붙어 있던 옛 주소를 같은 규칙으로 고친다.
pub fn heading_id(text: &str) -> String {
    let full = plain_line(&wiki_text(text, false, None));
    let rest = full.trim_start_matches(|c: char| lead_emoji(c) || c.is_whitespace());
    let plain = if rest.is_empty() { full.as_str() } else { rest };
    let mut out = String::new();
    for c in plain.chars() {
        if c.is_whitespace() || c == '-' {
            if !out.is_empty() && !out.ends_with('-') {
                out.push('-');
            }
        } else if !c.is_control() && !"\"'<>&#?%\\".contains(c) {
            out.push(c);
        }
        if out.chars().count() >= 120 {
            break;
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// 제목 앞에서 빼는 이모지 글자: 그림 문자 블록, 이음(ZWJ)·변형 선택자·키캡·태그 글자.
/// 번호로 쓰는 ①(2460~)·❶(2776~2793)은 뺄 글자가 아니다. 범위를 바꾸면 `assets/edit.js` 의 같은 범위도 고친다.
fn lead_emoji(c: char) -> bool {
    matches!(c,
        '\u{1F000}'..='\u{1FAFF}' | '\u{2300}'..='\u{23FF}' | '\u{2600}'..='\u{2775}' | '\u{2794}'..='\u{27BF}'
        | '\u{2B00}'..='\u{2BFF}' | '\u{FE0E}' | '\u{FE0F}' | '\u{200D}' | '\u{20E3}' | '\u{E0020}'..='\u{E007F}')
}

/// 본문 맨 바깥 제목 하나(목차 한 줄). `level` 은 `#` 의 수다.
pub struct Head {
    pub level: usize,
    pub id: String,
    pub text: String,
}

/// `[[이름]]` 이 갈 곳. 이름 그대로 먼저, 없을 때만 경로의 마지막 조각으로 찾는다(DB `core.ref_target` 과 같은 차례).
pub fn wiki_find<'a>(w: &'a IndexMap<String, String>, aim: &str) -> Option<&'a String> {
    let key = wiki_key(aim);
    w.get(&key).or_else(|| w.get(&wiki_leaf(&key)?))
}

/// `\[(?P<label>[^\[\]\n]+)\]\((?P<url>DEST)TITLE\)`.
fn link(t: &[char], i: usize) -> Option<(Tok, usize)> {
    let q = run(t, i + 1, not_bracket);
    if q == i + 1 || !has(t, q, ']') || !has(t, q + 1, '(') {
        return None;
    }
    target(t, q + 2).map(|(url, end)| (Tok::Link { label: (i + 1, q), url: (q + 2, url) }, end))
}

/// `<(?P<aurl>(?i:https?://)[^<>\s]*)>`.
fn auto(t: &[char], i: usize) -> Option<(Tok, usize)> {
    let q = run(t, scheme(t, i + 1)?, |c| !matches!(c, '<' | '>') && !py::is_space(c));
    has(t, q, '>').then_some((Tok::Auto((i + 1, q)), q + 1))
}

/// `\]\([\s<]*(?i:https?://)[^\x00-\x20<>\x7f-\U0010ffff]*`.
fn broken(t: &[char], i: usize) -> Option<(Tok, usize)> {
    if !has(t, i + 1, '(') {
        return None;
    }
    let at = run(t, i + 2, |c| c == '<' || py::is_space(c));
    Some((Tok::Broken, run(t, scheme(t, at)?, url_ch)))
}

/// `(?<![\w/])(?i:https?://)[^\x00-\x20<>\x7f-\U0010ffff]+`.
fn bare(t: &[char], i: usize) -> Option<(Tok, usize)> {
    if i > 0 && (is_word(t[i - 1]) || t[i - 1] == '/') {
        return None;
    }
    let at = scheme(t, i)?;
    let q = run(t, at, url_ch);
    (q > at).then_some((Tok::Bare, q))
}

/// 한 번 그리는 동안의 각주. 정의(이름 → 설명, 적힌 차례)와 처음 부른 차례의 (이름, 부른 수).
// ponytail: 그리는 함수마다 인자를 늘리지 않으려고 스레드 칸에 둔다. 그리기가 겹쳐 돌지 않는 동안만 맞다
struct Notes {
    defs: IndexMap<String, String>,
    used: Vec<(String, usize)>,
}

thread_local! {
    static NOTES: std::cell::RefCell<Option<Notes>> = const { std::cell::RefCell::new(None) };
}

/// `\[\^(?P<name>[^\]\s]+)\]`. 정의가 있는 이름만 각주다. 처음 부른 차례로 번호를 단다.
fn note_ref(t: &[char], i: usize) -> Option<(Tok, usize)> {
    let q = run(t, i + 2, |c| c != ']' && !py::is_space(c));
    if q == i + 2 || !has(t, q, ']') {
        return None;
    }
    let name = text_of(&t[i + 2..q]);
    NOTES.with_borrow_mut(|notes| {
        let notes = notes.as_mut().filter(|n| n.defs.contains_key(&name))?;
        let n = match notes.used.iter().position(|u| u.0 == name) {
            Some(n) => n,
            None => {
                notes.used.push((name, 0));
                notes.used.len() - 1
            }
        };
        notes.used[n].1 += 1;
        Some((Tok::Note(n + 1, notes.used[n].1), q + 1))
    })
}

/// 맨 앞에서 시작하는 각주 정의 줄(`[^이름]: 설명`)의 이름과 설명.
fn note_def(line: &str) -> Option<(&str, &str)> {
    let (name, text) = line.strip_prefix("[^")?.split_once("]:")?;
    (!name.is_empty() && !name.contains(|c: char| c == ']' || py::is_space(c))).then_some((name, py::strip(text)))
}

/// 한 줄에서 코드(`` `…` ``) 밖, 탈출(`\[`)이 아닌 각주 부름의 이름들.
fn note_calls(line: &str, out: &mut Vec<String>) {
    let t: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < t.len() {
        i = match t[i] {
            '\\' if t.get(i + 1).is_some_and(char::is_ascii_punctuation) => i + 2,
            '`' => code(&t, i).map_or(i + 1, |(_, q)| q),
            '[' if has(&t, i + 1, '^') => {
                let q = run(&t, i + 2, |c| c != ']' && !py::is_space(c));
                if q > i + 2 && has(&t, q, ']') {
                    out.push(text_of(&t[i + 2..q]));
                }
                i + 2
            }
            _ => i + 1,
        };
    }
}

/// 본문에서 부르는 각주 정의 줄을 빈 줄로 바꿔(줄 번호는 그대로) 정의를 모은다.
/// 울타리 안 줄, 그리고 울타리·코드 안이나 탈출한 부름뿐인 정의는 글자 그대로 둔다.
fn take_notes(lines: &mut [String], fence: Option<Fence>) -> IndexMap<String, String> {
    let mut open = fence;
    let (mut found, mut calls) = (Vec::new(), Vec::new());
    for (n, line) in lines.iter().enumerate() {
        let (kind, at, m) = classify(line, 0);
        if kind == Kind::Fence {
            open = match (open, m) {
                (Some(f), _) if closes(m, f) => None,
                (None, Line::Fence { ch, len, .. }) => Some(Fence { ch, len, indent: at }),
                (o, _) => o,
            };
        } else if open.is_none()
            && let Some((name, _)) = note_def(line)
        {
            found.push((n, name.to_owned()));
        } else if open.is_none() {
            note_calls(line, &mut calls);
        }
    }
    let mut defs: IndexMap<String, String> = IndexMap::new();
    for (n, name) in found {
        if !calls.contains(&name) {
            continue;
        }
        let text = note_def(&lines[n]).map_or("", |d| d.1).to_owned();
        let def = defs.entry(name).or_default();
        *def = if def.is_empty() { text } else { format!("{def} {text}") };
        lines[n].clear();
    }
    defs
}

/// 각주를 모아 그린다. `body` 가 본문을 그리는 동안 부른 각주에 번호가 붙고, 본문 끝에 번호 차례로 목록을 단다.
/// 그리는 쪽이 부름으로 읽지 않은 정의(`[[^이름]]` 처럼 다른 표기 안)는 돌아가기 링크 없이 붙인다(글을 잃지 않게).
fn with_notes(mut lines: Vec<String>, fence: Option<Fence>, wiki: Wiki<'_>, body: impl FnOnce(&[String]) -> String) -> String {
    let defs = take_notes(&mut lines, fence);
    if defs.is_empty() {
        NOTES.set(None);
        return body(&lines);
    }
    NOTES.set(Some(Notes { defs, used: Vec::new() }));
    let html = body(&lines);
    let Some(Notes { defs, used }) = NOTES.take() else { return html };
    let rest = defs.keys().filter(|k| !used.iter().any(|u| &u.0 == *k)).map(|k| (k.clone(), 0)).collect::<Vec<_>>();
    let mut out = String::from("<section class=\"fns\"><ol>");
    for (n, (name, uses)) in used.into_iter().chain(rest).enumerate() {
        let n = n + 1;
        let back =
            if uses > 0 { format!(" <a class=\"fnback\" href=\"#-fnref-{n}\" aria-label=\"본문으로\">^</a>") } else { String::new() };
        out += &format!("<li id=\"-fn-{n}\">{}{back}</li>", inline(&defs[&name], wiki, None));
    }
    html + &out + "</ol></section>"
}

/// `(?<!c)c{n}(?P<x>[^c\s](?:[^c\n]*[^c\s])?)c{n}(?!c)`. 안쪽에 `c` 가 없으니 닫는 자리 후보는 하나다.
fn wrapped(t: &[char], i: usize, c: char, n: usize) -> Option<(Span, usize)> {
    if (i > 0 && t[i - 1] == c) || !(0..n).all(|k| has(t, i + k, c)) {
        return None;
    }
    let a = i + n;
    if t.get(a).is_none_or(|&x| x == c || py::is_space(x)) {
        return None;
    }
    let q = run(t, a + 1, |x| x != c && x != '\n');
    let shut = (0..n).all(|k| has(t, q + k, c)) && !has(t, q + n, c) && !py::is_space(t[q - 1]);
    shut.then_some(((a, q), q + n))
}

/// `(?<!\w)_(?P<u>[^_\s](?:[^_\n]*[^_\s])?)_(?!\w)`.
fn under(t: &[char], i: usize) -> Option<(Tok, usize)> {
    if i > 0 && is_word(t[i - 1]) {
        return None;
    }
    let a = i + 1;
    if t.get(a).is_none_or(|&x| x == '_' || py::is_space(x)) {
        return None;
    }
    let q = run(t, a + 1, |x| x != '_' && x != '\n');
    let shut = has(t, q, '_') && !py::is_space(t[q - 1]) && !t.get(q + 1).is_some_and(|&x| is_word(x));
    shut.then_some((Tok::Under((a, q)), q + 1))
}

/// `\$\$(?P<m>[^$]+)\$\$|\$(?P<m>[^$\s](?:[^$\n]*[^$\s])?)\$(?![0-9])`. 값을 적은 글(`$5 와 $10`)은 수식이 아니다.
/// 안쪽에 `$` 가 없으니 닫는 자리 후보는 하나다.
fn math(t: &[char], i: usize) -> Option<(Tok, usize)> {
    if has(t, i + 1, '$') {
        let q = run(t, i + 2, |x| x != '$');
        return (q > i + 2 && has(t, q, '$') && has(t, q + 1, '$')).then_some((Tok::Math((i + 2, q), true), q + 2));
    }
    let a = i + 1;
    if t.get(a).is_none_or(|&x| x == '$' || py::is_space(x)) {
        return None;
    }
    let q = run(t, a + 1, |x| x != '$' && x != '\n');
    let shut = has(t, q, '$') && !py::is_space(t[q - 1]) && !t.get(q + 1).is_some_and(char::is_ascii_digit);
    shut.then_some((Tok::Math((a, q), false), q + 1))
}

/// `INLINE` 의 한 시작점. 첫 글자가 대안을 가른다.
fn token(t: &[char], i: usize) -> Option<(Tok, usize)> {
    match t[i] {
        '\\' => t.get(i + 1).is_some_and(|c| c.is_ascii_punctuation()).then_some((Tok::Esc, i + 2)),
        '`' => code(t, i),
        '!' => embed(t, i),
        '[' if has(t, i + 1, '[') => wiki(t, i),
        '[' if has(t, i + 1, '^') => note_ref(t, i).or_else(|| link(t, i)),
        '[' => link(t, i),
        '<' if IN_CELL.get()
            && let Some(q) = br_at(t, i) =>
        {
            Some((Tok::Br, q))
        }
        '<' => auto(t, i),
        ']' => broken(t, i),
        'h' | 'H' => bare(t, i),
        '*' => wrapped(t, i, '*', 2).map(|(s, q)| (Tok::Strong(s), q)).or_else(|| wrapped(t, i, '*', 1).map(|(s, q)| (Tok::Em(s), q))),
        '_' => under(t, i),
        '$' => math(t, i),
        '~' => wrapped(t, i, '~', 2).map(|(s, q)| (Tok::Del(s), q)),
        '=' => wrapped(t, i, '=', 2).map(|(s, q)| (Tok::Mark(s), q)),
        _ => None,
    }
}

fn wiki_link(t: &[char], target: Span, alias: Option<Span>, wiki: Wiki<'_>) -> String {
    let aim = text_of(&t[target.0..target.1]);
    let aim = py::strip(&aim);
    let shown = e(&alias.map_or_else(|| wiki_shown(aim, wiki), |(a, b)| py::strip(&text_of(&t[a..b])).to_owned()));
    // NUMBER: #([0-9]{1,18}), re.A
    let number = aim.strip_prefix('#').filter(|d| (1..=18).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()));
    let frag = heading_frag(aim);
    let href = match (number, wiki) {
        (Some(n), Some(_)) => Some(format!("/item/{n}")),
        // 같은 노트 안 제목(`[[#절]]`). 제목 id 는 `render_doc` 이 단다
        (None, Some(_)) if wiki_key(aim).is_empty() => frag.as_ref().map(|f| format!("#{f}")),
        (_, Some(w)) if !w.is_empty() => wiki_find(w, aim).map(|h| frag.as_ref().map_or_else(|| h.clone(), |f| format!("{h}#{f}"))),
        _ => None,
    };
    match href {
        Some(h) if !h.is_empty() => format!("<a href=\"{}\">{shown}</a>", e(&h)),
        // 이어진 곳이 없는 이름: 누르면 찾아 열거나 그 이름으로 새 노트(`/open`). 링크를 그리는 화면에서만
        _ if number.is_none() && wiki.is_some() && !wiki_key(aim).is_empty() => {
            format!("<a class=\"wnew\" href=\"/open?{}\">{shown}</a>", e(&py::urlencode(&[("name", wiki_key(aim).as_str())])))
        }
        _ => shown,
    }
}

fn bare_html(t: &[char], from: usize, to: usize) -> String {
    let url = &t[from..to];
    let next_alnum = t.get(to).is_some_and(|&c| py::is_alnum(c));
    if url.last().is_some_and(|c| "/=?&#%-_+(".contains(*c)) && next_alnum {
        return esc(url);
    }
    let opens = url.iter().filter(|&&c| c == '(').count();
    let (mut closes, mut cut) = (url.iter().filter(|&&c| c == ')').count(), url.len());
    // 앞머리의 `/` 는 어느 쪽도 아니라서 cut 이 0 까지 가지 않는다
    while cut > 0 {
        let c = url[cut - 1];
        if !("?!.,:;*_~'\"".contains(c) || (c == ')' && closes > opens)) {
            break;
        }
        closes -= usize::from(c == ')');
        cut -= 1;
    }
    let (link, rest) = url.split_at(cut);
    (if allowed(link) { anchor(link, &short_url(link)) } else { esc(link) }) + &esc(rest)
}

/// `![설명](/img/번호)` 꼴이 글자까지 맞을 때만 그림이다. 붙여 넣어 이 서버에 올린 것만 가리킨다(`/image`).
/// 다른 주소의 그림, 제목이 붙은 것, `![[…]]` 는 지금처럼 글자로 둔다. 바깥 주소를 그리면 글을 여는 것만으로 그쪽에 요청이 간다.
fn image(t: &[char]) -> Option<String> {
    let close = t.iter().position(|&c| c == ']')?;
    let (mut alt, rest) = (&t[2..close], &t[close + 1..]);
    let id = rest.strip_prefix(&['(', '/', 'i', 'm', 'g', '/'])?.strip_suffix(&[')'])?;
    if id.is_empty() || id.len() > 18 || !id.iter().all(char::is_ascii_digit) {
        return None;
    }
    // `![설명|300]`, `![설명|50%]`: 마지막 `|` 뒤는 너비다. 받을 수 없는 값이면 크기만 버린다
    let mut width = String::new();
    // 표처럼 `\|` 는 세로줄 탈출이다. 크기를 가르지 않고 설명에는 `|` 로 남는다
    if let Some(bar) = (0..alt.len()).rev().find(|&k| alt[k] == '|' && (k == 0 || alt[k - 1] != '\\')) {
        let size = text_of(&alt[bar + 1..]);
        let (num, max) = size.strip_suffix('%').map_or((size.as_str(), 2000), |n| (n, 100));
        if (1..=4).contains(&num.len()) && num.bytes().all(|b| b.is_ascii_digit()) && (1..=max).contains(&num.parse::<u32>().unwrap_or(0)) {
            width = format!(" width=\"{}{}\"", num.parse::<u32>().unwrap_or(0), if max == 100 { "%" } else { "" });
        }
        alt = &alt[..bar];
    }
    Some(format!("<img src=\"/img/{}\" alt=\"{}\"{width} loading=\"lazy\">", text_of(id), esc(alt).replace("\\|", "|")))
}

fn token_html(t: &[char], tok: Tok, from: usize, to: usize, wiki: Wiki<'_>) -> String {
    let wrap = |tag: &str, (a, b): Span| format!("<{tag}>{}</{tag}>", inline(&text_of(&t[a..b]), wiki, None));
    match tok {
        Tok::Esc => esc(&t[from + 1..from + 2]),
        Tok::Code((a, b)) => format!("<code>{}</code>", esc(&t[a..b])),
        Tok::Embed => image(&t[from..to]).unwrap_or_else(|| esc(&t[from..to])),
        Tok::Broken => esc(&t[from..to]),
        Tok::Wiki { target, alias } => wiki_link(t, target, alias, wiki),
        Tok::Link { label, url } => {
            let u = &t[url.0..url.1];
            let name = &t[label.0..label.1];
            if allowed(u) { anchor(u, &if name == u { short_url(u) } else { esc(name) }) } else { esc(&t[from..to]) }
        }
        Tok::Auto((a, b)) => {
            let u = &t[a..b];
            if allowed(u) { anchor(u, &short_url(u)) } else { esc(&t[from..to]) }
        }
        Tok::Bare => bare_html(t, from, to),
        Tok::Strong(s) => wrap("strong", s),
        Tok::Em(s) | Tok::Under(s) => wrap("em", s),
        Tok::Del(s) => wrap("del", s),
        Tok::Mark(s) => wrap("mark", s),
        Tok::Note(n, k) => {
            let at = if k == 1 { String::new() } else { format!("-{k}") };
            format!("<sup class=\"fnref\"><a id=\"-fnref-{n}{at}\" href=\"#-fn-{n}\">{n}</a></sup>")
        }
        Tok::Br => "<br>".to_owned(),
        Tok::Math((a, b), block) => mathml::render(&text_of(&t[a..b]), block).unwrap_or_else(|| esc(&t[from..to])),
    }
}

fn inline(text: &str, wiki: Wiki<'_>, end: Option<&str>) -> String {
    let t: Vec<char> = text.chars().collect();
    let stop = end.filter(|x| text.ends_with(x)).map(|x| t.len() - x.chars().count());
    let mut out = String::new();
    let (mut at, mut i) = (0, 0);
    while i < t.len() {
        let Some((tok, to)) = token(&t, i) else {
            i += 1;
            continue;
        };
        out.push_str(&esc(&t[at..i]));
        // 잘림 표시(...)는 주소 글자라 맨 주소 토큰이 표시까지 삼킬 수 있다
        if matches!(tok, Tok::Bare) && stop.is_some_and(|s| to >= s) {
            out.push_str(&esc(&t[i..to]));
        } else {
            out.push_str(&token_html(&t, tok, i, to, wiki));
        }
        at = to;
        i = to;
    }
    out.push_str(&esc(&t[at..]));
    out
}

fn lines_html(lines: &[String], wiki: Wiki<'_>, end: Option<&str>) -> String {
    inline(&lines.join("\n"), wiki, end).replace('\n', "<br>")
}

/// 커버(2026-12-14). 글이 그림 한 장뿐인 문단으로 시작하면 그 그림이 커버다(`p.cover`, 캡션 없음). 공유 화면(share_server 의 top)과 같은 규칙이다:
/// 본문이 그림 한 줄로 시작하면 커버. 노트 화면은 제목 줄을 비운 뒤라 「# 제목」 바로 아래 그림도 맨 앞이다.
fn cover_first(html: String) -> String {
    // 고치는 화면용 그리기(render_live_doc)는 문단에 줄 번호(`data-l`)를 단다. 그 속성은 그대로 둔다
    let made = || {
        let (attr, rest) = html.strip_prefix("<p")?.split_once('>')?;
        let line = attr.strip_suffix(" class=\"pics n1\"").unwrap_or(attr);
        let numbered =
            line.strip_prefix(" data-l=\"").and_then(|d| d.strip_suffix('"')).is_some_and(|d| d.bytes().all(|b| b.is_ascii_digit()));
        if !line.is_empty() && !numbered {
            return None;
        }
        let rest = if line.len() < attr.len() { rest.strip_prefix("<span class=\"fig\">")? } else { rest };
        let (img, after) = rest.strip_prefix("<img src=\"/img/")?.split_once("\">")?;
        let (tail, after) = after.split_once("</p>")?;
        (tail.is_empty() || tail == "</span>" || tail.starts_with("<span class=\"cap\">"))
            .then(|| format!("<p{line} class=\"cover\"><img src=\"/img/{img}\"></p>{after}"))
    };
    made().unwrap_or(html)
}

/// 그림만 있는 문단(2026-12-14). 그림이 둘 이상이면 두세 칸 묶음(`p.pics.n2`·`n3`)이고, 설명(alt)은 그림 아래 캡션(`span.cap`)이다.
/// 붙여 넣을 때 들어가는 기본 설명 「그림」(compose.js)은 캡션으로 내지 않는다.
/// 설명 없는 그림 한 장은 예전 그대로 `<p><img></p>` 라 `None` 이다. `<img>` 글자는 그대로 둔다(공유 서버가 주소를 바꿔 쓴다).
fn pics_html(html: &str) -> Option<String> {
    let (mut rest, mut imgs) = (html, Vec::new());
    loop {
        rest = rest.trim_start().strip_prefix("<br>").unwrap_or(rest).trim_start();
        if rest.is_empty() {
            break;
        }
        let end = rest.strip_prefix("<img src=\"/img/").and_then(|_| rest.find("\">"))? + 2;
        imgs.push(&rest[..end]);
        rest = &rest[end..];
    }
    fn cap(img: &str) -> Option<&str> {
        img.split_once(" alt=\"").and_then(|x| x.1.split_once('"')).map(|x| x.0).filter(|a| !a.is_empty() && *a != "그림")
    }
    imgs.first()?;
    if let [img] = imgs[..] {
        cap(img)?;
    }
    let figs: String = imgs
        .iter()
        .map(|i| format!("<span class=\"fig\">{i}{}</span>", cap(i).map_or(String::new(), |c| format!("<span class=\"cap\">{c}</span>"))))
        .collect();
    Some(format!("<p class=\"pics n{}\">{figs}</p>", imgs.len().min(3)))
}

/// 문단. 들여 쓴 줄이 없으면 예전 그대로다. 있으면 단계가 같은 이웃 줄끼리 묶어 들여 쓴 묶음을 `span.inN`(줄 상자)으로 감싼다.
/// 묶음 사이는 상자가 줄을 바꾸니 `<br>` 을 두지 않는다. 글 안 표시(굵게 등)는 묶음 안에서만 짝을 찾는다.
fn para_html(body: &[String], levels: &[usize], wiki: Wiki<'_>, end: Option<&str>) -> String {
    if levels.iter().all(|&n| n == 0) {
        let html = lines_html(body, wiki, end);
        return pics_html(&html).unwrap_or_else(|| format!("<p>{html}</p>"));
    }
    let (mut out, mut i) = (String::from("<p>"), 0);
    while i < body.len() {
        let n = levels[i];
        let j = (i..body.len()).find(|&k| levels[k] != n).unwrap_or(body.len());
        let html = lines_html(&body[i..j], wiki, end.filter(|_| j == body.len()));
        out += &if n == 0 { html } else { format!("<span class=\"in{n}\">{html}</span>") };
        i = j;
    }
    out + "</p>"
}

/// 따로 선 수식. 넓으면 옆으로 민다. 그릴 수 없으면 적은 글 그대로 둔다.
fn math_html(text: &str) -> String {
    match mathml::render(text, true) {
        Some(m) => format!("<div class=\"scroll\">{m}</div>"),
        None => format!("<p>{}</p>", e(&format!("$$\n{text}\n$$")).replace('\n', "<br>")),
    }
}

/// 코드 블록. 아는 언어면 구문 강조(`hilite`), `mermaid` 면 표시만 달아 둔다: 화면 스크립트(`assets/mermaid.js`)가 그림으로 바꾸고,
/// 스크립트가 없거나 그리지 못하면 이 원문 그대로 보인다.
fn code_html(lang: &str, lines: &[String]) -> String {
    let text = lines.join("\n");
    if lang == "mermaid" {
        return format!("<pre class=\"mermaid\"><code>{}</code></pre>", e(&text));
    }
    format!("<pre><code>{}</code></pre>", hilite::code(lang, &text).unwrap_or_else(|| e(&text)))
}

fn item_html(lines: &[Part], wiki: Wiki<'_>, end: Option<&str>) -> String {
    let (mut out, mut text) = (String::new(), Vec::new());
    for line in lines {
        match line {
            Part::Text(s) => text.push(s.clone()),
            Part::Code(lang, body) => {
                out += &lines_html(&text, wiki, None);
                out += &code_html(lang, body);
                text.clear();
            }
        }
    }
    out + &lines_html(&text, wiki, end)
}

fn list_html(items: &[Item], wiki: Wiki<'_>, end: Option<&str>, live: bool) -> String {
    let (mut out, mut stack): (String, Stack) = (String::new(), Vec::new());
    for (n, it) in items.iter().enumerate() {
        let (closed, same) = nest(&mut stack, it);
        for tag in closed {
            out += &format!("</li></{tag}>");
        }
        if same {
            out += "</li>";
        } else if it.tag == "ol" && it.start != Some(1) {
            out += &format!("<ol start=\"{}\">", it.start.unwrap_or(0));
        } else {
            out += &format!("<{}>", it.tag);
        }
        let ticked = |m: char| if m == ' ' { "" } else { " checked" };
        let boxed = it.mark.map(|m| match live {
            true => format!("<input type=\"checkbox\"{} data-line=\"{}\" aria-label=\"할 일 표시\"> ", ticked(m), it.line),
            false => format!("<input type=\"checkbox\"{} disabled> ", ticked(m)),
        });
        let class = if boxed.is_some() { " class=\"task\"" } else { "" };
        out += &match live {
            true => format!("<li{class} data-l=\"{}\">", it.line),
            false => format!("<li{class}>"),
        };
        out += boxed.as_deref().unwrap_or("");
        out += &item_html(&it.lines, wiki, end.filter(|_| n + 1 == items.len()));
    }
    for (_, tag) in stack.iter().rev() {
        out += &format!("</li></{tag}>");
    }
    out
}

/// 표 칸 안 줄바꿈 표기(`<br>`·`<br/>`·`<br />`)의 끝 위치. 이 모양만 받는다.
fn br_at(t: &[char], i: usize) -> Option<usize> {
    ["<br>", "<br/>", "<br />"].iter().find(|b| t[i..].starts_with(&b.chars().collect::<Vec<_>>())).map(|b| i + b.len())
}

thread_local! {
    /// 표 칸을 그리는 중인가. 그동안만 `<br>` 이 줄바꿈 토큰이다(굵게 안쪽을 다시 그릴 때도 이어진다)
    static IN_CELL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 표 칸 하나. 코드·링크 글·위키 링크 밖의 `<br>` 은 정해진 `<br>` 로 그린다(`Tok::Br`). 굵게·취소선·형광펜이 `<br>` 을 걸쳐도 짝이 그대로다.
/// 링크 글과 위키 링크(대상·별칭) 안의 `<br>` 은 글자로 남는다.
fn cell_html(c: &str, wiki: Wiki<'_>, end: Option<&str>) -> String {
    IN_CELL.set(true);
    let html = inline(c, wiki, end);
    IN_CELL.set(false);
    html
}

/// 표의 한 줄. `r` 이 머리보다 길면 마지막 칸에 닿지 않는다.
fn row_html(tag: &str, r: &[String], width: usize, wiki: Wiki<'_>, end: Option<&str>) -> String {
    let mut out = String::new();
    for (n, c) in r.iter().take(width).enumerate() {
        out += &format!("<{tag}>{}</{tag}>", cell_html(c, wiki, end.filter(|_| n + 1 == r.len())));
    }
    out
}

fn table_html(rows: &[Vec<String>], wiki: Wiki<'_>, end: Option<&str>) -> String {
    let (head, body) = rows.split_first().map_or((&[][..], &[][..]), |(h, b)| (&h[..], b));
    let mut out = format!("<div class=\"scroll\"><table><thead><tr>{}</tr></thead><tbody>", row_html("th", head, head.len(), wiki, None));
    for (n, r) in body.iter().enumerate() {
        out += &format!("<tr>{}</tr>", row_html("td", r, head.len(), wiki, end.filter(|_| n + 1 == body.len())));
    }
    out + "</tbody></table></div>"
}

/// `CALLOUT.match`: `\[!([A-Za-z0-9-]+)\]([+-]?)`. `(이름, 접기, 나머지)`. 접기는 `-` 면 닫힌 채, `+` 면 열린 채 접는 문단이다.
fn callout(s: &str) -> Option<(&str, Option<bool>, &str)> {
    let rest = s.strip_prefix("[!")?;
    let n = rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'-').count();
    let after = rest[n..].strip_prefix(']').filter(|_| n > 0)?;
    let fold = match after.chars().next() {
        Some('+') => Some(true),
        Some('-') => Some(false),
        _ => None,
    };
    Some((&rest[..n], fold, if fold.is_some() { &after[1..] } else { after }))
}

/// 알림 상자 이름을 네 가지 색으로 모은다(옵시디언 이름). `(class 꼬리, 제목이 없을 때 쓸 이름)`. 모르는 이름은 메모다.
fn tone(name: &str) -> (&'static str, &'static str) {
    match name.to_ascii_lowercase().as_str() {
        "tip" | "hint" | "important" | "success" | "check" | "done" | "question" | "help" | "faq" => ("tip", "팁"),
        "warning" | "caution" | "attention" => ("warn", "주의"),
        "danger" | "error" | "bug" | "failure" | "fail" | "missing" => ("danger", "위험"),
        _ => ("note", "메모"),
    }
}

/// 배치 상자 이름. 알림 상자와 같은 문법(`> [!이름] 제목`)이고 안쪽 글은 보통 마크다운이다. 모양은 CSS(`.bx-*`)가 그린다.
/// `stats` 숫자 칸(목록 한 줄이 칸 하나, 굵은 글이 큰 숫자), `cols` 단 나누기(`---` 줄에서 단이 갈린다),
/// `cards` 카드 묶음(목록 한 줄이 카드 하나), `steps` 진행 순서(번호 목록이 이어진 단계).
/// `board`·`gallery` 는 안쪽의 표 하나를 다르게 보여 준다([`board_html`], [`gallery_html`]). 글에 남는 것은 표 그대로다.
/// `type` 은 틀 항목 표가 들어갈 자리다([`type_slot`]). 글에 남는 것은 틀 이름과 고른 것뿐이고 줄은 틀 항목이 정본이다.
fn layout(name: &str) -> Option<&'static str> {
    ["stats", "cols", "cards", "steps", "board", "gallery", "type"].into_iter().find(|k| name.eq_ignore_ascii_case(k))
}

/// 배치 상자(`div.bx.bx-<종류>`). 제목은 적었을 때만 나온다. 접기 표시(`-`·`+`)는 보지 않는다.
fn layout_html(kind: &str, title: &str, body: &[String], wiki: Wiki<'_>, depth: usize, end: Option<&str>) -> String {
    if let ("board" | "gallery", Some(rows)) = (kind, only_table(body, depth + 1)) {
        return if kind == "board" { board_html(title, &rows, wiki) } else { gallery_html(title, &rows, wiki) };
    }
    if kind == "type" && !title.is_empty() {
        return type_slot(title, body);
    }
    let title = if title.is_empty() {
        String::new()
    } else {
        format!("<p class=\"co-t\">{}</p>", inline(title, wiki, end.filter(|_| body.is_empty())))
    };
    let inner = if kind == "cols" {
        let parts: Vec<&[String]> = body.split(|l| py::strip(l) == "---").collect();
        let last = parts.len() - 1;
        let cols: String = parts
            .iter()
            .enumerate()
            .map(|(n, part)| format!("<div>{}</div>", blocks_html(part, wiki, depth + 1, None, end.filter(|_| n == last), false, None)))
            .collect();
        format!("<div class=\"bx-row\">{cols}</div>")
    } else {
        blocks_html(body, wiki, depth + 1, None, end, false, None)
    };
    format!("<div class=\"bx bx-{kind}\">{title}{inner}</div>")
}

/// 틀 항목 표 자리(`> [!type] 틀 이름`). 제목이 틀 이름이고 안쪽 줄은 고른 것(`찾기: 말` 같은 줄)이다. 둘 다 글자 그대로 낸다.
/// 항목 화면이 이 자리를 표로 바꾼다(`pages::type_embed`). 표를 읽을 수 없는 곳(공유 화면, 미리보기)에서는 이 글이 그대로 보인다.
fn type_slot(name: &str, body: &[String]) -> String {
    let lines: String = body.iter().map(|l| py::strip(l)).filter(|l| !l.is_empty()).map(|l| format!("<p>{}</p>", e(l))).collect();
    format!("<div class=\"bx bx-type\"><p class=\"co-t\">{}</p>{lines}</div>", e(name))
}

/// 안쪽이 표 하나뿐이면 그 표의 줄들(첫 줄이 머리). 아니면 `None`(보통 글로 그린다).
fn only_table(body: &[String], depth: usize) -> Option<Vec<Vec<String>>> {
    let mut blocks = group(body, depth, None).into_iter();
    match (blocks.next(), blocks.next()) {
        (Some((Block::Table(rows), _, _)), None) if !rows.is_empty() && !rows[0].is_empty() => Some(rows),
        _ => None,
    }
}

/// 보드. 표의 줄을 칸 하나의 값으로 묶어 값마다 한 줄기(`div.bx-lane`)로 보여 준다. 묶는 칸은 제목에 적은 머리 이름이고,
/// 없거나 그런 머리가 없으면 마지막 칸이다. 줄기는 값이 처음 나온 차례다. 카드의 제목은 묶는 칸이 아닌 첫 칸이고 나머지 칸은 `머리 값` 으로 붙는다.
fn board_html(title: &str, rows: &[Vec<String>], wiki: Wiki<'_>) -> String {
    let head = &rows[0];
    let by = head.iter().position(|h| !title.is_empty() && h == title).unwrap_or(head.len() - 1);
    let name = Some(usize::from(by == 0 && head.len() > 1));
    let mut lanes: Vec<(&str, Vec<&Vec<String>>)> = Vec::new();
    for r in &rows[1..] {
        let key = r.get(by).map_or("", String::as_str);
        match lanes.iter_mut().find(|(k, _)| *k == key) {
            Some((_, got)) => got.push(r),
            None => lanes.push((key, vec![r])),
        }
    }
    let mut out = String::from("<div class=\"bx bx-board\">");
    for (key, got) in lanes {
        let key = if key.is_empty() { "없음".to_owned() } else { cell_html(key, wiki, None) };
        out += &format!("<div class=\"bx-lane\"><p class=\"co-t\">{key} <span>{}</span></p><ul>", got.len());
        for r in got {
            out += &format!("<li>{}</li>", card_cells(head, r, name, Some(by), wiki));
        }
        out += "</ul></div>";
    }
    out + "</div>"
}

/// 카드로 보는 표. 줄 하나가 카드 하나다. 그림만 든 칸은 카드 맨 위 표지가 되고, 그림이 아닌 첫 칸이 카드 제목이다.
fn gallery_html(title: &str, rows: &[Vec<String>], wiki: Wiki<'_>) -> String {
    let head = &rows[0];
    let title = if title.is_empty() { String::new() } else { format!("<p class=\"co-t\">{}</p>", inline(title, wiki, None)) };
    let mut out = format!("<div class=\"bx bx-cards bx-gallery\">{title}<ul>");
    for r in &rows[1..] {
        let cover: String = r.iter().take(head.len()).filter(|c| pic(c)).map(|c| cell_html(c, wiki, None)).collect();
        let name = (0..head.len()).find(|&n| r.get(n).is_some_and(|c| !pic(c) && !c.is_empty()));
        out += &format!("<li>{cover}{}</li>", card_cells(head, r, name, None, wiki));
    }
    out + "</ul></div>"
}

/// 칸에 그림 하나만 있는가(`![설명](주소)`).
fn pic(c: &str) -> bool {
    c.starts_with("![") && c.ends_with(')') && c.matches("![").count() == 1
}

/// 카드 안쪽. `name` 칸이 제목(`strong`), `skip` 칸과 빈 칸·그림 칸은 빼고 나머지는 `머리 값` 한 줄씩(`span`).
/// 제목으로 쓸 칸이 없으면(`None`, 그림만 있는 줄) 제목을 내지 않는다.
fn card_cells(head: &[String], r: &[String], name: Option<usize>, skip: Option<usize>, wiki: Wiki<'_>) -> String {
    let mut out =
        name.map_or(String::new(), |n| format!("<strong>{}</strong>", r.get(n).map_or(String::new(), |c| cell_html(c, wiki, None))));
    for (n, c) in r.iter().enumerate().take(head.len()) {
        if Some(n) != name && Some(n) != skip && !c.is_empty() && !pic(c) {
            out += &format!("<span><b>{}</b> {}</span>", cell_html(&head[n], wiki, None), cell_html(c, wiki, None));
        }
    }
    out
}

/// 인용이 `[!이름]` 으로 시작하면 알림 상자(`div.co`), 이름 뒤에 `-`·`+` 가 붙으면 접는 문단(`details.co`)이다.
/// 첫 줄의 나머지가 제목이고 둘째 줄부터가 안쪽이다. 아니면 그냥 인용이다.
fn quote_html(lines: &[String], wiki: Wiki<'_>, depth: usize, end: Option<&str>) -> String {
    let first = lines.first().map(|l| l.trim_start_matches(py::is_space));
    let Some((name, fold, rest)) = first.and_then(callout) else {
        return format!("<blockquote>{}</blockquote>", blocks_html(lines, wiki, depth + 1, None, end, false, None));
    };
    let rest = py::strip(rest);
    if let Some(kind) = layout(name) {
        return layout_html(kind, rest, &lines[1..], wiki, depth, end);
    }
    let (class, label) = tone(name);
    let title = if rest.is_empty() { label.to_owned() } else { inline(rest, wiki, end.filter(|_| lines.len() == 1)) };
    let body = blocks_html(&lines[1..], wiki, depth + 1, None, end, false, None);
    match fold {
        None => format!("<div class=\"co co-{class}\"><p class=\"co-t\">{title}</p>{body}</div>"),
        Some(open) => {
            let open = if open { " open" } else { "" };
            format!("<details class=\"co co-{class}\"{open}><summary>{title}</summary>{body}</details>")
        }
    }
}

/// 한 줄 문단에 `[[이름]]` 하나만 있고 그 이름이 열 곳이 있으면 카드(`div.wcard`)로 그린다. 열 곳이 없으면 `None`(글자 문단 그대로).
fn card(body: &[String], levels: &[usize], w: Wiki<'_>) -> Option<String> {
    let [line] = body else { return None };
    if levels.iter().any(|&n| n > 0) {
        return None;
    }
    let t: Vec<char> = line.chars().collect();
    if !(has(&t, 0, '[') && has(&t, 1, '[')) {
        return None;
    }
    let (Tok::Wiki { target, alias }, end) = wiki(&t, 0)? else { return None };
    let html = wiki_link(&t, target, alias, w);
    // 이어진 곳이 없는 이름(`a.wnew`)과 같은 노트 안 제목(`[[#절]]`)은 카드로 만들지 않는다
    (end == t.len() && html.starts_with("<a href=\"/")).then(|| format!("<div class=\"wcard\">{html}</div>"))
}

/// 맨 앞 태그에 원문 줄 번호(`data-l`)를 단다. 쓰는 칸을 열 때 누른 블록의 줄에 커서를 놓는 데 쓴다.
fn at_line(html: String, line: usize) -> String {
    let cut = html[1..].find([' ', '>']).map_or(html.len(), |n| n + 1);
    format!("{} data-l=\"{line}\"{}", &html[..cut], &html[cut..])
}

/// `live` 는 맨 바깥 할 일 상자에 원문 줄 번호를 달고 누를 수 있게 둔다. 인용 안쪽은 줄이 어긋나 늘 막는다.
/// 맨 바깥 블록과 맨 바깥 목록의 항목에는 시작 줄(`data-l`)도 단다.
fn blocks_html(
    lines: &[String],
    wiki: Wiki<'_>,
    depth: usize,
    fence: Option<Fence>,
    end: Option<&str>,
    live: bool,
    mut heads: Option<&mut Vec<Head>>,
) -> String {
    let mut out = String::new();
    let live = live && depth == 0;
    for (block, last, line) in group(lines, depth, fence) {
        let end = end.filter(|_| last);
        let html = match block {
            Block::Para(body, levels) => card(&body, &levels, wiki).unwrap_or_else(|| para_html(&body, &levels, wiki, end)),
            Block::Heading(level, text) => {
                let tag = format!("h{}", (level + 2).min(6));
                let id = heads.as_deref_mut().map(|h| take_id(h, level, &text, wiki)).unwrap_or_default();
                let at = if id.is_empty() { String::new() } else { format!(" id=\"{}\"", e(&id)) };
                format!("<{tag}{at}>{}</{tag}>", inline(&text, wiki, end))
            }
            Block::Rule => "<hr>".to_owned(),
            Block::Fence(lang, body) => code_html(&lang, &body),
            Block::Quote(body) => quote_html(&body, wiki, depth, end),
            Block::List(items) => {
                out += &list_html(&items, wiki, end, live);
                continue;
            }
            Block::Table(rows) => table_html(&rows, wiki, end),
            Block::Math(text) => math_html(&text),
        };
        out += &if live { at_line(html, line) } else { html };
    }
    out
}

/// 별칭 없는 `[[대상]]` 의 보이는 글. 경로는 끝 이름만, `[[#절]]` 은 「절」, `[[노트#절]]` 은 「노트 > 절」.
/// `[[#번호]]` 는 그대로다. 갈 곳(`wiki_find`)과 제목 id(`heading_id`)는 이 글을 쓰지 않는다.
/// 이름에 `/` 가 있어도 그 이름 그대로 이어진 노트가 있으면(`wiki` 에 있음, 제목에 `/` 가 든 노트) 전체 이름을 보인다.
/// 끝 조각으로 찾았거나 못 찾았거나 이어진 곳을 모르면(`wiki` 없음) 끝 이름이다. 보일 글이 비면 원래 글이다(`[[##]]`).
fn wiki_shown(aim: &str, wiki: Wiki<'_>) -> String {
    let aim = py::strip(aim);
    let (name, sect) = aim.split_once('#').unwrap_or((aim, ""));
    let name = py::strip(name);
    if name.is_empty() && (sect.is_empty() || sect.bytes().all(|b| b.is_ascii_digit())) {
        return aim.to_owned();
    }
    let whole = wiki.is_some_and(|w| w.contains_key(&wiki_key(aim)));
    let name = if whole { name.to_owned() } else { wiki_leaf(name).unwrap_or_else(|| name.to_owned()) };
    let parts = sect.split('#').map(py::strip).filter(|p| !p.is_empty());
    let shown = std::iter::once(name.as_str()).filter(|n| !n.is_empty()).chain(parts).collect::<Vec<_>>().join(" > ");
    if shown.is_empty() { aim.to_owned() } else { shown }
}

/// 미리보기 글자. `[[대상|별칭]]` 은 별칭, `[[대상]]` 은 보이는 글(`wiki_shown`)만 남기고 나머지는 그대로 둔다(`render` 의 링크 글자와 같다).
pub fn wiki_plain(text: &str) -> String {
    wiki_text(text, true, None)
}

/// `shown` 이 거짓이면 별칭 없는 링크를 대상 글 그대로 남긴다(제목 id 규칙, 바꾸면 절 주소가 바뀐다).
fn wiki_text(text: &str, shown: bool, links: Wiki<'_>) -> String {
    let t: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < t.len() {
        if has(&t, i, '[')
            && has(&t, i + 1, '[')
            && let Some((Tok::Wiki { target, alias }, end)) = wiki(&t, i)
        {
            match alias {
                Some((a, b)) => out.push_str(py::strip(&text_of(&t[a..b]))),
                None if shown => out.push_str(&wiki_shown(&text_of(&t[target.0..target.1]), links)),
                None => out.push_str(py::strip(&text_of(&t[target.0..target.1]))),
            }
            i = end;
            continue;
        }
        out.push(t[i]);
        i += 1;
    }
    out
}

/// 미리보기 한 줄에서 마크다운 표기를 떼고 글자만 남긴다(노트 목록, 검색). 줄 머리의 제목(`# `), 인용(`> `), 목록(`- `),
/// 할 일 칸(`[ ] `), 표의 바깥 세로줄과 줄 안의 굵게(`**`), 취소선(`~~`), 코드(`` ` ``), 링크(`[글](주소)`)를 뗀다.
/// 코드 울타리와 표 구분 줄은 빈 글이 된다. `#3437` 처럼 뒤에 빈칸이 없는 `#` 은 본문이라 그대로 둔다.
pub fn plain_line(line: &str) -> String {
    let mut t = line.trim();
    if t.starts_with("```") || t.starts_with("~~~") {
        return String::new();
    }
    if t.len() > 1 && t.starts_with('|') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
        return String::new();
    }
    loop {
        let before = t;
        if let Some(r) = t.strip_prefix('>') {
            t = r.trim_start();
        }
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            t = t[hashes..].trim_start();
        }
        for mark in ["- ", "* ", "+ "] {
            if let Some(r) = t.strip_prefix(mark) {
                t = r.trim_start();
            }
        }
        for mark in ["[ ] ", "[x] ", "[X] "] {
            if let Some(r) = t.strip_prefix(mark) {
                t = r.trim_start();
            }
        }
        if t == before {
            break;
        }
    }
    let row = t.starts_with('|') && t.ends_with('|') && t.len() > 1;
    if row {
        t = t[1..t.len() - 1].trim();
    }
    let c: Vec<char> = t.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if (has(&c, i, '*') && has(&c, i + 1, '*')) || (has(&c, i, '~') && has(&c, i + 1, '~')) {
            i += 2;
            continue;
        }
        if c[i] == '`' {
            i += 1;
            continue;
        }
        if row
            && c[i] == '<'
            && let Some(q) = br_at(&c, i)
        {
            out.push_str(" / ");
            i = q;
            continue;
        }
        let open = if has(&c, i, '!') && has(&c, i + 1, '[') {
            Some(i + 1)
        } else if c[i] == '[' {
            Some(i)
        } else {
            None
        };
        if let Some(a) = open
            && let Some(b) = (a + 1..c.len()).find(|k| c[*k] == ']')
            && has(&c, b + 1, '(')
            && let Some(z) = (b + 2..c.len()).find(|k| c[*k] == ')')
        {
            out.extend(&c[a + 1..b]);
            i = z + 1;
            continue;
        }
        out.push(c[i]);
        i += 1;
    }
    out.trim().to_owned()
}

/// 글에 적힌 `[[이름]]` 의 이름들(적힌 순서, 겹치지 않게). `[[#번호]]` 와 첨부(`![[…]]`)는 뺀다.
/// 코드 안에 적힌 표기도 담길 수 있다. 그릴 때는 쓰이지 않으니 찾는 쪽에서 몇 개 더 찾을 뿐이다.
pub fn wiki_names(text: &str) -> Vec<String> {
    let t: Vec<char> = text.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if t[i] == '['
            && has(&t, i + 1, '[')
            && (i == 0 || t[i - 1] != '!')
            && let Some((Tok::Wiki { target, .. }, end)) = wiki(&t, i)
        {
            let aim = text_of(&t[target.0..target.1]);
            let name = wiki_key(&aim);
            if !name.is_empty() && !out.contains(&name) {
                out.push(name);
            }
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

pub fn render(text: &str, wiki: Wiki<'_>, cont: bool, cut: bool, mark: &str) -> String {
    render_in(text, wiki, cont, cut, mark, None)
}

fn render_in(text: &str, wiki: Wiki<'_>, cont: bool, cut: bool, mark: &str, heads: Option<&mut Vec<Head>>) -> String {
    let word = text.rsplit(py::is_space).next().unwrap_or("");
    let end = (cut && !word.is_empty() && word.contains("://")).then_some(mark);
    let joined = if cut { format!("{text}{mark}") } else { text.to_owned() };
    let lines: Vec<String> = joined.replace("\r\n", "\n").replace('\r', "\n").split('\n').map(str::to_owned).collect();
    let fence = if cont { open_fence(&lines) } else { None };
    with_notes(lines, fence, wiki, |lines| blocks_html(lines, wiki, 0, fence, end, false, heads))
}

/// 고칠 수 있는 노트 본문 전체. `render` 와 같되 맨 바깥 할 일 상자를 누를 수 있다(`data-line` 은 원문 줄).
/// 쪽으로 나뉘거나 잘린 본문에는 쓰지 않는다. 줄 번호가 원문과 어긋난다.
// 노트 화면은 제목 id 를 다는 `render_live_doc` 을 쓴다
pub fn render_live(text: &str, wiki: Wiki<'_>) -> String {
    let lines: Vec<String> = text.replace("\r\n", "\n").replace('\r', "\n").split('\n').map(str::to_owned).collect();
    with_notes(lines, None, wiki, |lines| blocks_html(lines, wiki, 0, None, None, true, None))
}

/// 제목 id 를 하나 정해 목차에 넣는다. 같은 id 가 앞에 있으면 `-2`, `-3` 을 붙인다. 글이 없는 제목은 id 가 없다.
fn take_id(heads: &mut Vec<Head>, level: usize, text: &str, wiki: Wiki<'_>) -> String {
    let base = heading_id(text);
    if base.is_empty() {
        return base;
    }
    let mut id = base.clone();
    let mut n = 1;
    if taken(&id) {
        n = 2;
        id = format!("{base}-2");
    }
    while heads.iter().any(|h| h.id == id) {
        n += 1;
        id = format!("{base}-{n}");
    }
    heads.push(Head { level, id: id.clone(), text: plain_line(&wiki_text(text, true, wiki)) });
    id
}

/// 노트 화면의 본문(`render` 나 `render_live` 와 같다). 맨 바깥 제목에 id 를 달고 그 목록(목차)도 준다.
/// `[[노트#절]]`, `[[#절]]` 이 이 id 로 간다. 한 화면에 한 번만 쓴다(id 가 겹치지 않게).
pub fn render_doc(text: &str, wiki: Wiki<'_>, cont: bool, cut: bool) -> (String, Vec<Head>) {
    let mut heads = Vec::new();
    let html = render_in(text, wiki, cont, cut, "", Some(&mut heads));
    (if cont { html } else { cover_first(html) }, heads)
}

/// 쪽 경계를 옮길 때 원래 자리에서 앞으로 볼 글자 수. 쪽이 이만큼까지 짧아질 수 있다.
const SEAM_BACK: usize = 4000;

/// API 가 글자 수로 자른 쪽들(줄·낱말 가운데서 끊긴다)을 화면에 보일 쪽으로 다시 나눈다. 쪽 수는 그대로다.
/// 경계마다 원래 자리에서 `SEAM_BACK` 글자 안쪽으로 거슬러 가며 고른다: 빈 줄 뒤나 들여 쓰지 않은 제목 줄 앞(코드 울타리 밖) → 표·울타리 밖 줄 머리 → 아무 줄 머리.
/// 앞 두 단계에서는 바로 앞 글 줄이 제목인 자리를 빼서 제목이 본문과 함께 다음 쪽으로 간다.
/// 표 가운데서 끊으면 다음 쪽 앞에 그 표의 머리 두 줄을, 코드 울타리 안에서 끊으면 여는 울타리 줄을 붙인다.
/// 그래서 쪽마다 홀로 그려도 된다(`render_doc` 의 cont=false). 줄 머리가 없으면 원래 자리 그대로다.
/// 경계는 그 앞의 글과 바로 다음 쪽만 본다. 그래서 n 쪽은 1~n+1 쪽만 받아 나눠도 모든 쪽으로 나눈 것과 같다.
/// ponytail: 한 줄이 두 쪽(8천 자)보다 길면 위 「1~n+1 쪽만」이 깨져 이웃 쪽이 겹치거나 빈다(지금 가장 긴 줄 1813자).
/// 고치려면 후보 줄의 종류를 다음 쪽 끝까지 자른 글로 정한다.
/// ponytail: 맨 바깥 울타리만 센다. 목록 안 코드(들여 쓴 울타리)·`$$` 수식 안 빈 줄에서도 끊을 수 있고,
/// `$$` 수식 안의 `#` 줄도 1순위 후보가 될 수 있다(지금 데이터에 없음).
/// 근본 고침은 렌더러 `group()` 결과에서 후보를 고르는 것.
/// ponytail: 경계마다 처음부터 훑고 표 머리를 거슬러 찾아 일이 쪽 수 × 줄 수로 는다(295 는 0.1초). 수 MB 노트에서만 문제다.
pub fn seam_pages(pages: &[String]) -> Vec<String> {
    if pages.len() < 2 {
        return pages.to_vec();
    }
    let text = pages.concat();
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let line = |k: usize| lines[k].trim_end_matches(['\n', '\r']);
    // 줄마다 (바이트 시작, 글자 시작, 울타리 안에서 시작하면 여는 줄)
    let mut starts: Vec<(usize, usize, Option<usize>)> = Vec::new();
    let (mut byte, mut ch, mut open): (usize, usize, Option<(Fence, usize)>) = (0, 0, None);
    for (k, raw) in lines.iter().enumerate() {
        starts.push((byte, ch, open.map(|o| o.1)));
        let (kind, at, m) = classify(line(k), 0);
        if kind == Kind::Fence {
            open = match (open, m) {
                (Some((f, _)), _) if closes(m, f) => None,
                (None, Line::Fence { ch, len, .. }) => Some((Fence { ch, len, indent: at }, k)),
                (o, _) => o,
            };
        }
        byte += raw.len();
        ch += raw.chars().count();
    }
    let row = |k: usize| starts[k].2.is_none() && classify(line(k), 0).0 == Kind::Row;
    let blank = |k: usize| line(k).trim().is_empty();
    let code = |k: usize| starts[k].2.is_some();
    // 줄마다 그 앞의 마지막 글 줄(빈 줄 건너)
    let mut last_text: Vec<Option<usize>> = Vec::with_capacity(lines.len());
    for k in 0..lines.len() {
        last_text.push(if k > 0 && !blank(k - 1) { Some(k - 1) } else { last_text.get(k.wrapping_sub(1)).copied().flatten() });
    }
    // 바로 앞 글 줄이 제목인가. 그 뒤에서 끊으면 제목만 앞 쪽 끝에 남는다
    let after_head = |k: usize| last_text[k].is_some_and(|j| !code(j) && classify(line(j), 0).0 == Kind::Heading);
    // 들여 쓰지 않은 제목 줄(위에 빈 줄이 없어도 블록 사이다)
    let head = |k: usize| !code(k) && matches!(classify(line(k), 0), (Kind::Heading, 0, _));
    // 경계: (바이트 자리, 그 자리에서 시작하는 줄 번호. 줄 머리가 아니면 없음)
    let (mut cuts, mut mark): (Vec<(usize, Option<usize>)>, usize) = (Vec::new(), 0);
    for p in &pages[..pages.len() - 1] {
        mark += p.chars().count();
        let prev = cuts.last().map_or(0, |c| c.0);
        // 원래 자리 앞(같은 자리 포함)의 줄 머리들. 앞 경계와 첫 줄은 빼고, 가까운 것부터
        let near: Vec<usize> =
            (1..lines.len()).rev().filter(|&k| starts[k].1 <= mark && starts[k].1 + SEAM_BACK >= mark && starts[k].0 > prev).collect();
        let pick = near
            .iter()
            .find(|&&k| !code(k) && (blank(k - 1) || head(k)) && !blank(k) && !after_head(k))
            .or_else(|| near.iter().find(|&&k| !code(k) && !(row(k) && row(k - 1)) && !after_head(k)))
            .or_else(|| near.first());
        cuts.push(match pick {
            Some(&k) => (starts[k].0, Some(k)),
            None => (text.char_indices().nth(mark).map_or(text.len(), |x| x.0).max(prev), None),
        });
    }
    let mut out = Vec::new();
    let mut from = (0, None);
    for &cut in cuts.iter().chain([&(text.len(), None)]) {
        let mut page = String::new();
        // 표 가운데서 시작하는 쪽: 그 표의 머리 줄과 구분 줄을 앞에 붙인다.
        // 머리는 그리는 쪽처럼 '|' 든 줄 묶음에서 두 줄이 표 머리가 되는 첫 줄이다(묶음 맨 윗줄이 표 위 '|' 문단일 수 있다)
        if let Some(k) = from.1
            && row(k)
            && row(k - 1)
        {
            let mut top = k - 1;
            while top > 0 && row(top - 1) {
                top -= 1;
            }
            let pair = |h: usize| [line(h).to_owned(), line(h + 1).to_owned()];
            if let Some(h) = (top..k - 1).find(|&h| table_start(&pair(h), 0, 0)) {
                page += &format!("{}\n{}\n", line(h), line(h + 1));
            }
        }
        // 울타리 안에서 시작하는 쪽: 여는 울타리 줄을 앞에 붙인다. 줄 가운데(글자 자리)서 끊었으면 그 줄로 본다
        let at = from.1.unwrap_or_else(|| starts.partition_point(|s| s.0 <= from.0).saturating_sub(1));
        if from.0 > 0
            && let Some(o) = starts[at].2
        {
            page += line(o);
            page.push('\n');
        }
        page += &text[from.0..cut.0];
        out.push(page);
        from = cut;
    }
    out
}

/// 쪽으로 나뉜 본문의 「제목 id → 그 제목이 있는 쪽(1부터)」. 같은 id 가 여러 쪽에 있으면 처음 쪽이다.
/// 쪽마다 노트 화면(`pages/item.rs`)과 같이 그린다: 노트 1쪽은 첫 줄 「# 제목」을 빼고(`title`),
/// `render_doc(쪽, cont=false, cut=다음 쪽이 있음)` 이 단 id(쪽은 `seam_pages` 라 홀로 그려진다). 절 주소가 가는 쪽과 끊긴 링크 판정이 이 표 하나를 쓴다.
pub fn page_heads(pages: &[String], title: Option<&str>) -> IndexMap<String, usize> {
    let mut out = IndexMap::new();
    for (k, page) in pages.iter().enumerate() {
        let shown = match title {
            Some(t) if k == 0 => without_title_line(page, t),
            _ => std::borrow::Cow::Borrowed(page.as_str()),
        };
        for h in render_doc(&shown, None, false, k + 1 < pages.len()).1 {
            out.entry(h.id).or_insert(k + 1);
        }
    }
    out
}

/// `render_live` 에 `render_doc` 처럼 제목 id 를 단 것.
pub fn render_live_doc(text: &str, wiki: Wiki<'_>) -> (String, Vec<Head>) {
    let mut heads = Vec::new();
    let lines: Vec<String> = text.replace("\r\n", "\n").replace('\r', "\n").split('\n').map(str::to_owned).collect();
    let html = with_notes(lines, None, wiki, |lines| blocks_html(lines, wiki, 0, None, None, true, Some(&mut heads)));
    (cover_first(html), heads)
}

/// 미연결 언급 잇기: 본문에서 `name` 을 링크 없이 적은 첫 자리를 `[[name]]` 으로 바꾼 글. 없으면 `None`.
/// 코드 울타리 안, `` `코드` ``, `[[링크]]`, `![[첨부]]` 안은 건너뛴다(DB `core.mention_line` 과 같은 규칙).
pub fn mention_spot(body: &str, name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let mut fence: Option<(char, usize)> = None;
    let mut at = 0;
    for line in body.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let opener = fence_in(line.trim_end_matches(['\n', '\r'])).map(|(c, n, _)| (c, n));
        if let Some((c, n)) = fence {
            if opener.is_some_and(|(oc, on)| oc == c && on >= n) {
                fence = None;
            }
            continue;
        }
        if opener.is_some() {
            fence = opener;
            continue;
        }
        if let Some(i) = plain_spot(line, name) {
            let i = start + i;
            return Some(format!("{}[[{name}]]{}", &body[..i], &body[i + name.len()..]));
        }
    }
    None
}

/// 줄 안에서 `name` 이 코드와 [[ ]] 밖에 처음 나오는 바이트 자리.
fn plain_spot(line: &str, name: &str) -> Option<usize> {
    let b = line.as_bytes();
    let mut masked = vec![false; b.len()];
    // `[^`]*` 쌍을 왼쪽부터
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'`'
            && let Some(j) = line[i + 1..].find('`')
        {
            masked[i..=i + 1 + j].iter_mut().for_each(|m| *m = true);
            i += j + 2;
            continue;
        }
        i += 1;
    }
    // !?\[\[[^]]*\]\] 를 코드 밖에서
    let mut i = 0;
    while i + 1 < b.len() {
        if !masked[i]
            && b[i] == b'['
            && b[i + 1] == b'['
            && let Some(j) = line[i + 2..].find(']')
            && b.get(i + 2 + j + 1) == Some(&b']')
            && !masked[i + 2..i + 2 + j + 2].iter().any(|m| *m)
        {
            let from = if i > 0 && b[i - 1] == b'!' && !masked[i - 1] { i - 1 } else { i };
            masked[from..i + 2 + j + 2].iter_mut().for_each(|m| *m = true);
            i += j + 4;
            continue;
        }
        i += 1;
    }
    line.match_indices(name).map(|(k, _)| k).find(|&k| !masked[k..k + name.len()].iter().any(|m| *m))
}

/// 본문 첫 줄이 「# 제목」이면 그 제목(DB 의 `core.title_line` 과 같은 규칙). 틀 없는 노트는 이 줄이 곧 노트 제목이다.
/// 첫 줄만 보고, #는 하나에 뒤에 빈칸이 있어야 한다. 끝의 닫는 #(「# 제목 #」)는 뺀다.
pub fn title_line(text: &str) -> Option<String> {
    let first = text.split('\n').next().unwrap_or("").trim_end_matches([' ', '\t', '\r']);
    let rest = first.strip_prefix('#')?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let rest = rest.trim_start_matches([' ', '\t']);
    let bare = rest.trim_end_matches('#');
    let rest = if bare != rest && bare.ends_with([' ', '\t']) { bare } else { rest };
    let t = rest.trim_matches([' ', '\t']);
    (!t.is_empty()).then(|| t.to_owned())
}

/// 맨 앞 빈 줄 뒤 첫 「# 제목」이 화면 제목(`title`)과 같으면 그 줄을 빈 줄로 바꾼 본문. 제목이 두 번 보이지 않게 한다.
/// 글자·숫자와 `#`·`+` 만 견줘서 띄어쓰기·문장부호·기호·이모지만 다른 것도 같다고 본다(`title_key`). 한쪽이 더 긴 것은 다르다.
/// 앞 날짜(`2026-05-13 `)는 한쪽에만 있으면 같고, 둘 다 있으면 날짜도 같아야 한다(`same_title`).
/// 줄을 지우지 않고 비우므로 할 일 상자의 원문 줄 번호(`render_live`)는 그대로다.
pub fn without_title_line<'a>(text: &'a str, title: &str) -> std::borrow::Cow<'a, str> {
    let lead = text.len() - text.trim_start_matches(|c: char| c.is_whitespace()).len();
    // 첫 글 줄의 시작(맨 앞 빈 줄 뒤). 줄 앞 공백은 제목 줄 규칙(`title_line`)이 따진다
    let at = text[..lead].rfind(['\r', '\n']).map_or(0, |i| i + 1);
    let rest = &text[at..];
    let first = &rest[..rest.find(['\r', '\n']).unwrap_or(rest.len())];
    let same = title_line(first).is_some_and(|t| t == title.trim() || same_title(&t, title));
    if same {
        // 줄 끝은 `\r`·`\n` 중 먼저 오는 곳(홀로 선 `\r` 도 줄바꿈이다. 그 뒤 줄까지 숨기면 상자 줄 번호가 밀린다)
        return std::borrow::Cow::Owned(text[..at].to_owned() + rest.find(['\r', '\n']).map_or("", |i| &rest[i..]));
    }
    std::borrow::Cow::Borrowed(text)
}

/// 띄어쓰기·문장부호·이모지만 다르거나, 한쪽에만 앞 날짜가 있는 제목. 둘 다 날짜가 있으면 날짜도 같아야 한다.
fn same_title(a: &str, b: &str) -> bool {
    let ((da, ka), (db, kb)) = (title_key(a), title_key(b));
    !ka.is_empty() && ka == kb && (da.is_none() || db.is_none() || da == db)
}

/// 제목을 견줄 글: (앞 날짜 `YYYY-MM-DD`·`YYYY.MM.DD` 의 숫자, 날짜를 뗀 글).
/// 글은 글자·숫자와 `#`·`+` 만 소문자로 남긴다(`C#` 과 `C++` 는 다르다. `↔`·`㈜`·이모지·문장부호는 빠진다).
/// 이모지는 `lead_emoji` 범위다. 그 밖의 글자 모양 기호(`Ⓜ`)는 글자로 남는다.
fn title_key(s: &str) -> (Option<[u32; 3]>, String) {
    let t: Vec<char> = s.trim().chars().collect();
    let digits = |i: usize, n: std::ops::RangeInclusive<usize>| {
        let k = run(&t, i, |c| c.is_ascii_digit()) - i;
        n.contains(&k).then_some(i + k)
    };
    let sep = |i: usize| t.get(i).is_some_and(|c| matches!(c, '-' | '.' | '/')).then_some(i + 1);
    let date = digits(0, 4..=4).and_then(sep).and_then(|i| digits(i, 1..=2)).and_then(sep).and_then(|i| digits(i, 1..=2));
    let date = date.filter(|&i| t.get(i).is_none_or(|c| !c.is_alphanumeric()));
    let ymd = date.map(|i| {
        let mut n = text_of(&t[..i]).split(['-', '.', '/']).map(|x| x.parse().unwrap_or(0)).collect::<Vec<u32>>();
        n.resize(3, 0);
        [n[0], n[1], n[2]]
    });
    // 유니코드가 글자로 치는 이모지(🅰️ 등)도 뺀다(`heading_id` 의 앞 이모지 범위와 같음)
    let keep = |c: char| (c.is_alphanumeric() && !lead_emoji(c)) || matches!(c, '#' | '+');
    (ymd, t[date.unwrap_or(0)..].iter().filter(|&&c| keep(c)).flat_map(|c| c.to_lowercase()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(s: &str) -> String {
        render(s, None, false, false, "")
    }

    #[test]
    fn page_heads_maps_ids_to_their_first_page_like_the_note_screen() {
        let pages = ["# 제목\n## 앞\n## 같음\n## 같음".to_owned(), "## 뒤\n## 같음".to_owned(), "## 끝".to_owned()];
        let got: Vec<(String, usize)> = page_heads(&pages, Some("제목")).into_iter().collect();
        let want = [("앞", 1), ("같음", 1), ("같음-2", 1), ("뒤", 2), ("끝", 3)];
        assert_eq!(got, want.map(|(id, p)| (id.to_owned(), p)));
        // 쪽마다 노트 화면과 같은 그리기다(1쪽만 제목 줄을 빼고, 쪽은 홀로 그린다: cont=false)
        for (k, page) in pages.iter().enumerate() {
            let shown = if k == 0 { without_title_line(page, "제목") } else { page.as_str().into() };
            for h in render_doc(&shown, None, false, k + 1 < pages.len()).1 {
                assert!(page_heads(&pages, Some("제목")).get(&h.id).is_some_and(|p| *p <= k + 1), "{}", h.id);
            }
        }
        // 노트가 아니면 첫 줄 제목도 절이다
        assert_eq!(page_heads(&pages[..1], None).get("제목"), Some(&1));
    }

    #[test]
    fn heading_id_skips_leading_emoji_only() {
        // 노션에서 가져온 제목은 앞에 이모지를 단다. 링크는 이모지 없이도, 같이 적어도 그 절로 간다
        for (text, id) in [
            ("🧼 개인 위생", "개인-위생"),
            ("개인 위생", "개인-위생"),
            ("🧼개인 위생", "개인-위생"),
            ("⚖\u{fe0f} 권리 및 클레임", "권리-및-클레임"),
            ("👨\u{200d}👩\u{200d}👧 가족", "가족"),
            ("🧼 📦  둘 셋", "둘-셋"),
            ("⭐ 별", "별"),
            // 번호로 쓰는 기호, 끝·가운데 이모지, 한글만인 제목은 그대로다
            ("③ 자금·대출 (D-120 ~ D-90)", "③-자금·대출-(D-120-~-D-90)"),
            ("❶ 첫째", "❶-첫째"),
            ("1\u{fe0f}\u{20e3} 하나", "1\u{fe0f}\u{20e3}-하나"),
            ("상담톡 ⭐", "상담톡-⭐"),
            ("가 🧼 나", "가-🧼-나"),
            ("한글 제목", "한글-제목"),
            // 이모지뿐이면 이모지가 id 다
            ("🧼", "🧼"),
        ] {
            assert_eq!(heading_id(text), id, "{text}");
        }
        assert_eq!(heading_frag("노트#🧼 개인 위생"), Some("개인-위생".to_owned()));
        assert_eq!(heading_frag("#개인 위생"), Some("개인-위생".to_owned()));
        let (html, heads) = render_doc("## 🧼 개인 위생\n[[#🧼 개인 위생]] [[#개인 위생]]", Some(&IndexMap::new()), false, false);
        assert_eq!(heads.iter().map(|h| (h.id.as_str(), h.text.as_str())).collect::<Vec<_>>(), [("개인-위생", "🧼 개인 위생")]);
        assert!(html.contains(r##"<h4 id="개인-위생">🧼 개인 위생</h4>"##), "{html}");
        assert_eq!(html.matches(r##"<a href="#개인-위생">"##).count(), 2, "{html}");
    }

    #[test]
    fn title_line_is_first_hash_line() {
        assert_eq!(title_line("# 스킬 사용법 (봇 포함)\n\n본문").as_deref(), Some("스킬 사용법 (봇 포함)"));
        assert_eq!(title_line("#  제목 #  \r\n둘").as_deref(), Some("제목"));
        assert_eq!(title_line("# C# 메모").as_deref(), Some("C# 메모"));
        assert_eq!(title_line("## 둘째 제목\n"), None);
        assert_eq!(title_line("#태그\n"), None);
        assert_eq!(title_line("\n# 둘째 줄"), None);
        assert_eq!(title_line("# \n"), None);
        assert_eq!(title_line(""), None);
    }

    #[test]
    fn same_title_line_is_blanked_keeping_line_numbers() {
        assert_eq!(without_title_line("# 제목\n\n- [ ] 할 일", "제목"), "\n\n- [ ] 할 일");
        assert_eq!(without_title_line("# 제목", " 제목 "), "");
        assert_eq!(without_title_line("# 다른 제목\n본문", "제목"), "# 다른 제목\n본문");
        assert_eq!(without_title_line("본문\n# 제목", "제목"), "본문\n# 제목");
    }

    #[test]
    fn blocks() {
        assert_eq!(md("# 제목 #\n\n문단\n둘째"), "<h3>제목</h3><p>문단<br>둘째</p>");
        assert_eq!(md("---\n> 인용\n```\n코드\n```"), "<hr><blockquote><p>인용</p></blockquote><pre><code>코드</code></pre>");
        assert_eq!(
            md("- [x] 끝\n- 둘\n  1. 셋"),
            "<ul><li class=\"task\"><input type=\"checkbox\" checked disabled> 끝</li><li>둘<ol><li>셋</li></ol></li></ul>"
        );
        assert_eq!(
            md("| a | b |\n|---|:-:|\n| 1 | 2 |"),
            "<div class=\"scroll\"><table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>1</td><td>2</td></tr></tbody></table></div>"
        );
    }

    #[test]
    fn marks_render_their_inside() {
        // 굵게·기울임·취소선·형광펜 안쪽도 코드·링크·주소·탈출을 그린다(#6240)
        assert_eq!(md("**`코드` 와 [[이름]]**"), "<p><strong><code>코드</code> 와 이름</strong></p>");
        assert_eq!(
            md("**[글](https://a.b) 1\\.**"),
            "<p><strong><a href=\"https://a.b\" rel=\"noopener noreferrer\">글</a> 1.</strong></p>"
        );
        assert_eq!(md("*`x`*"), "<p><em><code>x</code></em></p>");
        assert_eq!(md("~~**굵게**~~ ==`m`=="), "<p><del><strong>굵게</strong></del> <mark><code>m</code></mark></p>");
        // 코드 안의 표기는 글자다
        assert_eq!(md("`**a**`"), "<p><code>**a**</code></p>");
        assert_eq!(md("**<b>**"), "<p><strong>&lt;b&gt;</strong></p>");
    }

    #[test]
    fn table_cell_br_breaks_line() {
        let row = |cell: &str| md(&format!("| a |\n|---|\n| {cell} |"));
        let td = |inner: &str| {
            format!("<div class=\"scroll\"><table><thead><tr><th>a</th></tr></thead><tbody><tr><td>{inner}</td></tr></tbody></table></div>")
        };
        assert_eq!(row("하나<br>둘<br/>셋<br />넷"), td("하나<br>둘<br>셋<br>넷"));
        // 다른 모양, 코드 안, 표 밖은 글자다
        assert_eq!(row("가<BR>나<br x>"), td("가&lt;BR&gt;나&lt;br x&gt;"));
        assert_eq!(row("`a<br>b`"), td("<code>a&lt;br&gt;b</code>"));
        // 굵게·취소선·형광펜이 <br> 을 걸쳐도 짝을 잃지 않는다
        assert_eq!(row("**가<br>나**"), td("<strong>가<br>나</strong>"));
        assert_eq!(row("~~가<br/>나~~ ==다<br />라=="), td("<del>가<br>나</del> <mark>다<br>라</mark>"));
        assert_eq!(md("가<br>나"), "<p>가&lt;br&gt;나</p>");
        // 링크 글과 위키 링크 안의 <br> 은 글자다
        assert_eq!(row("[가<br>나](https://x.example)"), td(r#"<a href="https://x.example" rel="noopener noreferrer">가&lt;br&gt;나</a>"#));
        assert_eq!(row(r"[[이름\|가<br>나]]"), td("가&lt;br&gt;나"));
        // 한 줄 미리보기에서는 ' / '
        assert_eq!(plain_line("| 가<br>나 | 다 |"), "가 / 나 | 다");
        assert_eq!(plain_line("가<br>나"), "가<br>나");
    }

    #[test]
    fn wiki_link_text_drops_path_and_shows_section() {
        for (src, shown) in [
            ("[[자료/책장/이름]]", "이름"),
            ("[[../업체/이름]]", "이름"),
            ("[[#절]]", "절"),
            ("[[노트#절]]", "노트 &gt; 절"),
            ("[[폴더/노트#절]]", "노트 &gt; 절"),
            ("[[#123]]", "#123"),
            ("[[폴더/노트|별칭]]", "별칭"),
            // 보일 글이 비면 원래 글
            ("[[##]]", "##"),
        ] {
            assert_eq!(md(src), format!("<p>{shown}</p>"), "{src}");
        }
        assert_eq!(wiki_plain("가 [[폴더/노트#절]] [[#절]]"), "가 노트 > 절 절");
        // 제목 id 는 예전 규칙 그대로(절 주소가 바뀌지 않게)
        assert_eq!(heading_id("[[폴더/노트]] 정리"), "폴더/노트-정리");
    }

    #[test]
    fn plain_tokens_in_list_stay_text() {
        // 시각 범위·예약 번호·전화번호는 특수 문법이 아니다(2026-11-23 미리보기에서 목록이 세로로 쪼개진 일의 본문)
        assert_eq!(
            md("- 트리니티 B63R4W 15:30~16:25 1688-8686\n- 제주항공 UEKRHW 08:20~09:15 1599-1500"),
            "<ul><li>트리니티 B63R4W 15:30~16:25 1688-8686</li><li>제주항공 UEKRHW 08:20~09:15 1599-1500</li></ul>"
        );
    }

    #[test]
    fn indented_paragraph_lines() {
        // 들여 쓴 줄이 없거나 한 칸뿐이면 예전 그대로
        assert_eq!(md("가\n 나"), "<p>가<br>나</p>");
        assert_eq!(md("  가\n  나"), "<p><span class=\"in1\">가<br>나</span></p>");
        assert_eq!(md("가\n  나\n    다\n라"), "<p>가<span class=\"in1\">나</span><span class=\"in2\">다</span>라</p>");
        assert_eq!(md("\t가\n"), "<p><span class=\"in2\">가</span></p>");
        assert_eq!(md(&format!("{}가", " ".repeat(40))), "<p><span class=\"in6\">가</span></p>");
        // 목록에 달린 줄, 인용 안쪽, 코드는 건드리지 않는다
        assert_eq!(md("- 가\n  나"), "<ul><li>가<br>나</li></ul>");
        assert_eq!(md(">   가"), "<blockquote><p>가</p></blockquote>");
        assert_eq!(md("```\n  가\n```"), "<pre><code>  가</code></pre>");
        // 잘린 끝의 주소는 마지막 묶음에서만 글자로 둔다
        assert_eq!(render("  보기 http://a.b/c", None, false, true, "..."), "<p><span class=\"in1\">보기 http://a.b/c...</span></p>");
    }

    /// 언어를 적은 울타리는 구문 강조(`hilite`), `mermaid` 는 표시만 단 원문, 모르는 언어는 그대로다. 목록 안 코드도 같다.
    #[test]
    fn fenced_code_with_a_language() {
        assert_eq!(
            md("```rust\nlet x = 1;\n```"),
            "<pre><code><span class=\"hk\">let</span> x = <span class=\"hn\">1</span>;</code></pre>"
        );
        assert_eq!(md("~~~ Python title=\"a\"\nx = None\n~~~"), "<pre><code>x = <span class=\"hk\">None</span></code></pre>");
        assert_eq!(md("```mermaid\ngraph TD; A-->B\n```"), "<pre class=\"mermaid\"><code>graph TD; A--&gt;B</code></pre>");
        assert_eq!(md("```없는말\nlet <b>\n```"), "<pre><code>let &lt;b&gt;</code></pre>");
        assert_eq!(md("```\nlet x = 1;\n```"), "<pre><code>let x = 1;</code></pre>");
        assert_eq!(md("- 항목\n  ```py\n  x = 1\n  ```"), "<ul><li>항목<pre><code>x = <span class=\"hn\">1</span></code></pre></li></ul>");
        // 고치는 화면용 그리기는 줄 번호를 표시 앞에 단다(화면 스크립트는 pre.mermaid 로 찾는다)
        assert_eq!(render_live("```mermaid\nA\n```", None), "<pre data-l=\"0\" class=\"mermaid\"><code>A</code></pre>");
    }

    #[test]
    fn live_tasks_carry_source_lines() {
        assert_eq!(
            render_live("메모\n\n- [ ] 하나\n  - [x] 둘\n- 셋\n> - [ ] 인용", None),
            "<p data-l=\"0\">메모</p><ul><li class=\"task\" data-l=\"2\"><input type=\"checkbox\" data-line=\"2\" aria-label=\"할 일 표시\"> 하나<ul><li class=\"task\" data-l=\"3\"><input type=\"checkbox\" checked data-line=\"3\" aria-label=\"할 일 표시\"> 둘</li></ul></li><li data-l=\"4\">셋</li></ul><blockquote data-l=\"5\"><ul><li class=\"task\"><input type=\"checkbox\" disabled> 인용</li></ul></blockquote>"
        );
        // 울타리 안의 할 일 모양은 상자가 아니고, 뒤의 줄 번호는 원문 그대로다
        assert_eq!(
            render_live("```\n- [ ] 코드\n```\n- [x] 뒤", None),
            "<pre data-l=\"0\"><code>- [ ] 코드</code></pre><ul><li class=\"task\" data-l=\"3\"><input type=\"checkbox\" checked data-line=\"3\" aria-label=\"할 일 표시\"> 뒤</li></ul>"
        );
    }

    #[test]
    fn highlight_marks_like_strong() {
        assert_eq!(md("가 ==형광펜== 나"), "<p>가 <mark>형광펜</mark> 나</p>");
        assert_eq!(md("==<b>&=="), "<p><mark>&lt;b&gt;&amp;</mark></p>");
        // 비교식은 굵게와 같은 빈칸 규칙으로 막힌다
        assert_eq!(md("a == b == c"), "<p>a == b == c</p>");
        assert_eq!(md("===가==="), "<p>===가===</p>");
        assert_eq!(md("==가 ==나"), "<p>==가 ==나</p>");
    }

    /// 그림만 있는 문단: 둘 이상이면 묶음, 설명은 캡션, 글 맨 앞 그림 한 장은 커버. 글이 섞이면 예전 그대로다.
    #[test]
    fn picture_groups_captions_and_cover() {
        let i = |n: u8, alt: &str| format!("<img src=\"/img/{n}\" alt=\"{alt}\" loading=\"lazy\">");
        let fig = |n: u8, alt: &str, cap: &str| format!("<span class=\"fig\">{}{cap}</span>", i(n, alt));
        assert_eq!(md("![](/img/1)![그림](/img/2)"), format!("<p class=\"pics n2\">{}{}</p>", fig(1, "", ""), fig(2, "그림", "")));
        assert_eq!(
            md("![가](/img/1)\n![](/img/2) ![](/img/3)\n![](/img/4)"),
            format!(
                "<p class=\"pics n3\">{}{}{}{}</p>",
                fig(1, "가", "<span class=\"cap\">가</span>"),
                fig(2, "", ""),
                fig(3, "", ""),
                fig(4, "", "")
            )
        );
        assert_eq!(md("![그림](/img/1)"), format!("<p>{}</p>", i(1, "그림")));
        assert_eq!(
            md("![<b>](/img/1)"),
            format!("<p class=\"pics n1\">{}</p>", fig(1, "&lt;b&gt;", "<span class=\"cap\">&lt;b&gt;</span>"))
        );
        // 커버: 글(render_doc)이 그림 한 장뿐인 문단으로 시작할 때만이다. 이어지는 쪽(cont)과 글이 섞인 문단은 아니다
        let doc = |t: &str, cont: bool| render_doc(t, None, cont, false).0;
        let cover = format!("<p class=\"cover\">{}</p>", i(1, "입구"));
        assert_eq!(doc("![입구](/img/1)\n\n글", false), format!("{cover}<p>글</p>"));
        assert_eq!(doc("\n\n![](/img/1)", false), format!("<p class=\"cover\">{}</p>", i(1, "")));
        assert_eq!(render_live_doc("![입구](/img/1)", None).0, cover.replace("<p ", "<p data-l=\"0\" "));
        assert_eq!(doc("![입구](/img/1)", true), format!("<p class=\"pics n1\">{}</p>", fig(1, "입구", "<span class=\"cap\">입구</span>")));
        assert_eq!(doc("![가](/img/1)![나](/img/2)", false), md("![가](/img/1)![나](/img/2)"));
        assert_eq!(doc("![가](/img/1) 글", false), format!("<p>{} 글</p>", i(1, "가")));
        assert_eq!(doc("글\n\n![](/img/1)", false), format!("<p>글</p><p>{}</p>", i(1, "")));
        assert_eq!(md("앞 ![가](/img/1) ![나](/img/2)"), format!("<p>앞 {} {}</p>", i(1, "가"), i(2, "나")));
        assert_eq!(md("![가](/img/1) 뒤"), format!("<p>{} 뒤</p>", i(1, "가")));
    }

    #[test]
    fn image_size_after_bar() {
        // 설명이 있는 그림 한 장은 캡션이 붙는다
        let img = |alt: &str, w: &str| {
            format!(
                "<p class=\"pics n1\"><span class=\"fig\"><img src=\"/img/1\" alt=\"{alt}\"{w} loading=\"lazy\"><span class=\"cap\">{alt}</span></span></p>"
            )
        };
        assert_eq!(md("![고양이|300](/img/1)"), img("고양이", " width=\"300\""));
        assert_eq!(md("![고양이|50%](/img/1)"), img("고양이", " width=\"50%\""));
        assert_eq!(md("![고양이|2000](/img/1)"), img("고양이", " width=\"2000\""));
        assert_eq!(md("![고양이|100%](/img/1)"), img("고양이", " width=\"100%\""));
        // 상한을 넘거나 숫자·% 가 아니면 크기만 버린다
        for bad in ["2001", "0", "101%", "0%", "abc", "30px", "-5", "1.5", ""] {
            assert_eq!(md(&format!("![고양이|{bad}](/img/1)")), img("고양이", ""), "{bad}");
        }
        assert_eq!(md("![<b>\"|300](/img/1)"), img("&lt;b&gt;&quot;", " width=\"300\""));
        assert_eq!(md("![가|나|40](/img/1)"), img("가|나", " width=\"40\""));
        // 표처럼 `\|` 는 세로줄 탈출이다. 크기가 아니다
        assert_eq!(md("![가\\|300](/img/1)"), img("가|300", ""));
        assert_eq!(md("![고양이](/img/1)"), img("고양이", ""));
        // 바깥 주소는 크기가 있어도 그리지 않는다
        assert_eq!(md("![고양이|300](https://x.example/a.png)"), "<p>![고양이|300](https://x.example/a.png)</p>");
    }

    const BACK: &str = " <a class=\"fnback\" href=\"#-fnref-{n}\" aria-label=\"본문으로\">^</a>";

    fn note_ref(n: usize, id: &str) -> String {
        format!("<sup class=\"fnref\"><a id=\"-fnref-{id}\" href=\"#-fn-{n}\">{n}</a></sup>")
    }

    fn notes(rows: &[&str]) -> String {
        let li: String = rows
            .iter()
            .enumerate()
            .map(|(k, r)| format!("<li id=\"-fn-{}\">{r}{}</li>", k + 1, BACK.replace("{n}", &(k + 1).to_string())))
            .collect();
        format!("<section class=\"fns\"><ol>{li}</ol></section>")
    }

    #[test]
    fn footnotes_number_by_first_use() {
        assert_eq!(
            md("본문[^가] 그리고[^나]\n\n[^나]: 둘째\n[^가]: 첫째 **굵게**"),
            format!("<p>본문{} 그리고{}</p>{}", note_ref(1, "1"), note_ref(2, "2"), notes(&["첫째 <strong>굵게</strong>", "둘째"]))
        );
        // 같은 각주를 두 번 부르면 번호는 같고 부른 자리 id 는 겹치지 않는다. 돌아가기는 처음 부른 자리로
        assert_eq!(
            md("가[^a] 나[^a]\n\n[^a]: 설명"),
            format!("<p>가{} 나{}</p>{}", note_ref(1, "1"), note_ref(1, "1-2"), notes(&["설명"]))
        );
    }

    #[test]
    fn footnote_edges() {
        // 정의가 없는 참조, 아무도 안 부르는 정의, 코드 울타리 안 정의는 글자 그대로
        assert_eq!(md("[^없음] 글"), "<p>[^없음] 글</p>");
        assert_eq!(md("[^z]: 안 쓰임"), "<p>[^z]: 안 쓰임</p>");
        assert_eq!(md("가[^a]\n\n```\n[^a]: 코드\n```"), "<p>가[^a]</p><pre><code>[^a]: 코드</code></pre>");
        // 같은 이름의 정의가 여럿이면 차례로 이어 붙인다(글을 잃지 않는다)
        assert_eq!(md("가[^a]\n\n[^a]: 하나\n[^a]: 둘"), format!("<p>가{}</p>{}", note_ref(1, "1"), notes(&["하나 둘"])));
        // 이름과 설명은 이스케이프한다. 번호만 보인다
        assert_eq!(md("가[^<b>]\n\n[^<b>]: <i>설명</i>"), format!("<p>가{}</p>{}", note_ref(1, "1"), notes(&["&lt;i&gt;설명&lt;/i&gt;"])));
        // 코드 안이거나 탈출한 부름뿐이면 정의를 가져가지 않는다(정의 줄은 글자 그대로)
        assert_eq!(md("```\n[^a]\n```\n\n[^a]: 설명"), "<pre><code>[^a]</code></pre><p>[^a]: 설명</p>");
        assert_eq!(md("`[^a]`\n\n[^a]: 설명"), "<p><code>[^a]</code></p><p>[^a]: 설명</p>");
        assert_eq!(md("글 \\[^a]\n\n[^a]: 설명"), "<p>글 [^a]</p><p>[^a]: 설명</p>");
        // 진짜 부름이 하나라도 있으면 각주다
        assert_eq!(md("`[^a]` 가[^a]\n\n[^a]: 설명"), format!("<p><code>[^a]</code> 가{}</p>{}", note_ref(1, "1"), notes(&["설명"])));
        // 설명 안의 각주 부름은 각주가 되지 않는다
        assert_eq!(md("가[^a]\n\n[^a]: 또[^a]"), format!("<p>가{}</p>{}", note_ref(1, "1"), notes(&["또[^a]"])));
    }

    #[test]
    fn footnotes_keep_heading_ids_and_live_lines() {
        // 제목 id 는 `-` 로 시작하지 않아(heading_id) 각주 id 와 겹치지 않는다
        let (html, heads) = render_doc("# -fn-1\n\n가[^a]\n\n[^a]: 설명", None, false, false);
        assert_eq!(heads[0].id, "fn-1");
        assert!(html.starts_with("<h3 id=\"fn-1\">-fn-1</h3>") && html.contains("id=\"-fn-1\""), "{html}");
        // 정의 줄은 비운 줄이 되어 뒤 블록의 원문 줄 번호가 그대로다
        assert_eq!(
            render_live("가[^a]\n\n[^a]: 설명\n\n뒤", None),
            format!("<p data-l=\"0\">가{}</p><p data-l=\"4\">뒤</p>{}", note_ref(1, "1"), notes(&["설명"]))
        );
    }

    #[test]
    fn live_blocks_carry_start_lines() {
        // 맨 바깥 블록마다 시작 줄. 빈 줄은 블록이 아니고, 여러 줄 문단·표·수식은 첫 줄을 단다
        assert_eq!(
            render_live("# 제목\n\n가\n나\n\n---\n| a |\n|---|\n| 1 |\n$$\nx\n$$", None),
            "<h3 data-l=\"0\">제목</h3><p data-l=\"2\">가<br>나</p><hr data-l=\"5\"><div data-l=\"6\" class=\"scroll\"><table><thead><tr><th>a</th></tr></thead><tbody><tr><td>1</td></tr></tbody></table></div><div data-l=\"9\" class=\"scroll\"><math display=\"block\"><mi>x</mi></math></div>"
        );
        // 읽기 전용 그리기에는 달지 않는다
        assert!(!render("# 제목\n- 가", None, false, false, "").contains("data-l"));
    }

    #[test]
    fn inline_tokens() {
        assert_eq!(
            md("**굵게** *기울임* _밑줄_ ~~취소~~ `코드` \\*"),
            "<p><strong>굵게</strong> <em>기울임</em> <em>밑줄</em> <del>취소</del> <code>코드</code> *</p>"
        );
        assert_eq!(
            md("[글](http://a.b) [x](javascript:alert(1)) <http://c.d>"),
            "<p><a href=\"http://a.b\" rel=\"noopener noreferrer\">글</a> [x](javascript:alert(1)) <a href=\"http://c.d\" rel=\"noopener noreferrer\">c.d</a></p>"
        );
        assert_eq!(md("http://a.b/c). 끝 a_b_c"), "<p><a href=\"http://a.b/c\" rel=\"noopener noreferrer\">a.b/c</a>). 끝 a_b_c</p>");
        // 맨 주소는 보이는 글만 줄인다. 이름을 단 링크는 그대로다
        let web = |href: &str, text: &str| format!("<p><a href=\"{href}\" rel=\"noopener noreferrer\">{text}</a></p>");
        assert_eq!(md("https://www.a.b/"), web("https://www.a.b/", "a.b"));
        assert_eq!(md("[https://a.b/c](https://a.b/c)"), web("https://a.b/c", "a.b/c"));
        assert_eq!(md("[https://a.b/c](https://x.y)"), web("https://x.y", "https://a.b/c"));
        let long = format!("https://a.b/{}?q=1", "x".repeat(50));
        assert_eq!(md(&long), web(&long, &format!("a.b/{}...", "x".repeat(33))));
        let host = format!("https://{}.example/p", "a".repeat(50));
        assert_eq!(md(&host), web(&host, &format!("{}.example...", "a".repeat(50))));
        assert_eq!(md("https://"), "<p>https://</p>");
        assert_eq!(md("httpſ://a.b"), "<p>httpſ://a.b</p>");
        assert_eq!(md("xhttp://a.b"), "<p>xhttp://a.b</p>");
    }

    #[test]
    fn attached_files_are_plain_links() {
        // 붙인 파일은 보통 링크다. 화면 모양(칩)은 CSS 의 a[href^="/file/"] 가 맡고, 내려받기는 /file/번호 의 머리글이 맡는다
        assert_eq!(md("자료 [보고서 (최종).pdf](/file/3) 끝"), "<p>자료 <a href=\"/file/3\">보고서 (최종).pdf</a> 끝</p>");
        assert_eq!(md("[<b>.pdf](/file/4)"), "<p><a href=\"/file/4\">&lt;b&gt;.pdf</a></p>");
    }

    #[test]
    fn pasted_images() {
        assert_eq!(md("앞 ![그림 \"1\"](/img/12) 뒤"), "<p>앞 <img src=\"/img/12\" alt=\"그림 &quot;1&quot;\" loading=\"lazy\"> 뒤</p>");
        assert_eq!(md("![](/img/7)"), "<p><img src=\"/img/7\" alt=\"\" loading=\"lazy\"></p>");
        // 이 서버의 번호 주소가 글자까지 맞을 때만 그린다
        for s in [
            "![a](https://example.com/a.png)",
            "![a](/img/)",
            "![a](/img/1x)",
            "![a](/img/1 \"제목\")",
            "![a](/img/1234567890123456789)",
            "![a](//img/1)",
            "![a](/img/../edit)",
            "![[/img/1]]",
            "`![a](/img/1)`",
        ] {
            assert!(!md(s).contains("<img"), "{s}");
        }
    }

    #[test]
    fn math_inline_and_block() {
        assert_eq!(
            md("넓이 $x^2$ 와 $a*b*c$"),
            "<p>넓이 <math><msup><mi>x</mi><mn>2</mn></msup></math> 와 <math><mi>a</mi><mo>∗</mo><mi>b</mi><mo>∗</mo><mi>c</mi></math></p>"
        );
        // 값을 적은 글과 닫히지 않은 것은 그대로
        for s in ["$5 와 $10", "$5~$8", "a $ b $ c", "\\$x$", "$x", "$$", "$$x"] {
            assert!(!md(s).contains("<math"), "{s}");
        }
        assert_eq!(md("`$x$`"), "<p><code>$x$</code></p>");
        assert_eq!(md("```\n$$\nx\n$$\n```"), "<pre><code>$$\nx\n$$</code></pre>");
        let block = "<div class=\"scroll\"><math display=\"block\"><mi>a</mi><mo>−</mo><mi>b</mi></math></div>";
        assert_eq!(md("앞\n$$\na\n- b\n$$\n뒤"), format!("<p>앞</p>{block}<p>뒤</p>"));
        assert_eq!(md("$$a-b$$"), block);
        assert_eq!(md("> $$\n> a-b\n> $$"), format!("<blockquote>{block}</blockquote>"));
        assert_eq!(
            md("- 가 $$a-b$$\n  $$\n  x\n  $$"),
            "<ul><li>가 <math display=\"block\"><mi>a</mi><mo>−</mo><mi>b</mi></math><br><math display=\"block\"><mi>x</mi></math></li></ul>"
        );
        // 닫는 줄이 없으면 문단, 빈 수식은 적은 글 그대로
        assert_eq!(md("$$\na\n\n뒤"), "<p>$$<br>a</p><p>뒤</p>");
        assert_eq!(md("$$\n$$"), "<p>$$<br><br>$$</p>");
        assert_eq!(md("$<b>$"), "<p><math><mo>&lt;</mo><mi>b</mi><mo>&gt;</mo></math></p>");
    }

    #[test]
    fn wiki_targets() {
        let w: IndexMap<String, String> = [("가".to_owned(), "/x".to_owned())].into_iter().collect();
        assert_eq!(
            render("[[가|보임]] [[#7]] [[없음]]", Some(&w), false, false, ""),
            "<p><a href=\"/x\">보임</a> <a href=\"/item/7\">#7</a> <a class=\"wnew\" href=\"/open?name=%EC%97%86%EC%9D%8C\">없음</a></p>"
        );
        assert_eq!(render("[[#7]]", None, false, false, ""), "<p>#7</p>");
    }

    #[test]
    fn callouts_and_folds() {
        assert_eq!(md("> [!note] 알림\n> 본문"), "<div class=\"co co-note\"><p class=\"co-t\">알림</p><p>본문</p></div>");
        // 제목이 없으면 색 이름, 모르는 이름은 메모, 대소문자는 가리지 않는다
        assert_eq!(md("> [!TIP]\n> - 가"), "<div class=\"co co-tip\"><p class=\"co-t\">팁</p><ul><li>가</li></ul></div>");
        assert_eq!(md(">[!warning] **꼭**"), "<div class=\"co co-warn\"><p class=\"co-t\"><strong>꼭</strong></p></div>");
        assert_eq!(md("> [!bug] 버그"), "<div class=\"co co-danger\"><p class=\"co-t\">버그</p></div>");
        assert_eq!(md("> [!뭐든]"), "<blockquote><p>[!뭐든]</p></blockquote>");
        assert_eq!(md("> [!x-y] 가"), "<div class=\"co co-note\"><p class=\"co-t\">가</p></div>");
        // 접는 문단. - 는 닫힌 채, + 는 열린 채
        assert_eq!(md("> [!note]- 더 보기\n> 숨긴 글"), "<details class=\"co co-note\"><summary>더 보기</summary><p>숨긴 글</p></details>");
        assert_eq!(md("> [!tip]+\n> 가"), "<details class=\"co co-tip\" open><summary>팁</summary><p>가</p></details>");
        // 맨 바깥이면 줄 번호를 단다. 안쪽 할 일 상자는 누르지 못한다
        assert_eq!(
            render_live("가\n\n> [!note]- 접기\n> - [ ] 일", None),
            "<p data-l=\"0\">가</p><details data-l=\"2\" class=\"co co-note\"><summary>접기</summary><ul><li class=\"task\"><input type=\"checkbox\" disabled> 일</li></ul></details>"
        );
        // 이름이 아니면 그냥 인용
        assert_eq!(md("> [!] 가\n> [note] 나"), "<blockquote><p>[!] 가<br>[note] 나</p></blockquote>");
    }

    #[test]
    fn layout_boxes() {
        assert_eq!(
            md("> [!stats] 이번 주\n> - **4** 전체\n> - **25%** 완료"),
            "<div class=\"bx bx-stats\"><p class=\"co-t\">이번 주</p><ul><li><strong>4</strong> 전체</li><li><strong>25%</strong> 완료</li></ul></div>"
        );
        assert_eq!(
            md("> [!cols]\n> 왼쪽\n> ---\n> - 오른쪽"),
            "<div class=\"bx bx-cols\"><div class=\"bx-row\"><div><p>왼쪽</p></div><div><ul><li>오른쪽</li></ul></div></div></div>"
        );
        assert_eq!(md("> [!CARDS]\n> - **가** 나"), "<div class=\"bx bx-cards\"><ul><li><strong>가</strong> 나</li></ul></div>");
        assert_eq!(
            md("> [!steps]- 순서\n> 1. 가\n> 2. 나"),
            "<div class=\"bx bx-steps\"><p class=\"co-t\">순서</p><ol><li>가</li><li>나</li></ol></div>"
        );
        // 안쪽 글은 보통 글처럼 글자로 바뀐다
        assert_eq!(
            md("> [!cards] <b>\n> - <script>"),
            "<div class=\"bx bx-cards\"><p class=\"co-t\">&lt;b&gt;</p><ul><li>&lt;script&gt;</li></ul></div>"
        );
        assert_eq!(md("> [!cols]"), "<div class=\"bx bx-cols\"><div class=\"bx-row\"><div></div></div></div>");
    }

    #[test]
    fn table_views() {
        let t = "> | 할 일 | 상태 | 누구 |\n> |---|---|---|\n> | 견적 | 할 일 | 가 |\n> | 시안 | 진행 |  |\n> | 계약 | 할 일 | <나> |";
        // 묶는 칸을 안 적으면 마지막 칸, 적으면 그 머리의 칸. 줄기는 값이 처음 나온 차례, 빈 값은 「없음」
        assert_eq!(
            md(&format!("> [!board] 상태\n{t}")),
            "<div class=\"bx bx-board\">\
             <div class=\"bx-lane\"><p class=\"co-t\">할 일 <span>2</span></p><ul>\
             <li><strong>견적</strong><span><b>누구</b> 가</span></li><li><strong>계약</strong><span><b>누구</b> &lt;나&gt;</span></li></ul></div>\
             <div class=\"bx-lane\"><p class=\"co-t\">진행 <span>1</span></p><ul><li><strong>시안</strong></li></ul></div></div>"
        );
        let last = md(&format!("> [!board]\n{t}"));
        assert!(
            last.contains("<p class=\"co-t\">가 <span>1</span></p>") && last.contains("<p class=\"co-t\">없음 <span>1</span></p>"),
            "{last}"
        );
        assert!(last.contains("<li><strong>견적</strong><span><b>상태</b> 할 일</span></li>"), "{last}");
        // 첫 칸으로 묶으면 둘째 칸이 카드 제목
        assert!(md(&format!("> [!board] 할 일\n{t}")).contains("<p class=\"co-t\">견적 <span>1</span></p><ul><li><strong>할 일</strong>"));
        // 카드로 보는 표: 그림 칸은 표지, 그림이 아닌 첫 칸이 제목
        assert_eq!(
            md("> [!gallery] 메뉴\n> | 사진 | 이름 | 값 |\n> |---|---|---|\n> | ![라떼](/img/3) | 라떼 | 5,000 |\n> |  | 차 |  |"),
            "<div class=\"bx bx-cards bx-gallery\"><p class=\"co-t\">메뉴</p><ul>\
             <li><img src=\"/img/3\" alt=\"라떼\" loading=\"lazy\"><strong>라떼</strong><span><b>값</b> 5,000</span></li>\
             <li><strong>차</strong></li></ul></div>"
        );
        // 그림만 있는 줄은 표지 하나뿐이다(제목 자리에 그림을 또 그리지 않는다)
        assert_eq!(
            md("> [!gallery]\n> | 사진 | 이름 |\n> |---|---|\n> | ![라떼](/img/3) |  |"),
            "<div class=\"bx bx-cards bx-gallery\"><ul><li><img src=\"/img/3\" alt=\"라떼\" loading=\"lazy\"></li></ul></div>"
        );
        // 안쪽이 표 하나가 아니면 보통 글이다
        assert_eq!(md("> [!board]\n> 글"), "<div class=\"bx bx-board\"><p>글</p></div>");
    }

    #[test]
    fn lone_wiki_link_is_a_card() {
        let w: IndexMap<String, String> =
            [("가".to_owned(), "/item/3".to_owned()), ("<b>".to_owned(), "/project/4".to_owned())].into_iter().collect();
        let r = |s: &str| render(s, Some(&w), false, false, "");
        assert_eq!(r("[[가]]"), "<div class=\"wcard\"><a href=\"/item/3\">가</a></div>");
        assert_eq!(
            r("[[가|보임]]\n\n[[#9]]"),
            "<div class=\"wcard\"><a href=\"/item/3\">보임</a></div><div class=\"wcard\"><a href=\"/item/9\">#9</a></div>"
        );
        assert_eq!(r("[[<b>]]"), "<div class=\"wcard\"><a href=\"/project/4\">&lt;b&gt;</a></div>");
        // 다른 글과 함께거나, 두 줄이거나, 열 곳이 없거나, 들여 썼거나, 목록이면 예전 그대로
        assert_eq!(r("[[가]] 뒤"), "<p><a href=\"/item/3\">가</a> 뒤</p>");
        assert_eq!(r("[[가]]\n[[가]]"), "<p><a href=\"/item/3\">가</a><br><a href=\"/item/3\">가</a></p>");
        assert_eq!(r("[[없음]]"), "<p><a class=\"wnew\" href=\"/open?name=%EC%97%86%EC%9D%8C\">없음</a></p>");
        assert_eq!(r("  [[가]]"), "<p><span class=\"in1\"><a href=\"/item/3\">가</a></span></p>");
        assert_eq!(r("- [[가]]"), "<ul><li><a href=\"/item/3\">가</a></li></ul>");
        assert_eq!(render("[[가]]", None, false, false, ""), "<p>가</p>");
        assert_eq!(render_live("[[가]]", Some(&w)), "<div data-l=\"0\" class=\"wcard\"><a href=\"/item/3\">가</a></div>");
    }

    #[test]
    fn mention_spot_skips_code_and_links() {
        let body = "```\n카페 매뉴얼\n```\n`카페 매뉴얼` [[카페 매뉴얼 2]] ![[카페 매뉴얼.png]]\n앞 카페 매뉴얼 뒤 카페 매뉴얼";
        assert_eq!(
            mention_spot(body, "카페 매뉴얼").as_deref(),
            Some("```\n카페 매뉴얼\n```\n`카페 매뉴얼` [[카페 매뉴얼 2]] ![[카페 매뉴얼.png]]\n앞 [[카페 매뉴얼]] 뒤 카페 매뉴얼")
        );
        assert_eq!(mention_spot("`카페 매뉴얼` 과 [[카페 매뉴얼]]", "카페 매뉴얼"), None);
        assert_eq!(mention_spot("가 카페 매뉴얼", ""), None);
    }

    #[test]
    fn wiki_path_and_table_links() {
        let w: IndexMap<String, String> =
            [("책".to_owned(), "/item/1".to_owned()), ("가/나".to_owned(), "/item/2".to_owned()), ("나".to_owned(), "/item/3".to_owned())]
                .into_iter()
                .collect();
        let r = |s: &str| render(s, Some(&w), false, false, "");
        // 옵시디언 폴더 경로 링크는 마지막 조각으로, 이름 그대로 있으면 그쪽. 보이는 글은 끝 조각으로 찾았거나 못 찾았으면 끝 이름,
        // 이름 그대로 이어졌으면(제목에 `/` 가 든 노트) 전체 이름
        assert_eq!(r("[[자료/책장/책]] 뒤"), "<p><a href=\"/item/1\">책</a> 뒤</p>");
        assert_eq!(
            r("[[../업체/책#절|보임]] [[가/나]] [[다/라]]"),
            "<p><a href=\"/item/1#절\">보임</a> <a href=\"/item/2\">가/나</a> <a class=\"wnew\" href=\"/open?name=%EB%8B%A4%2F%EB%9D%BC\">라</a></p>"
        );
        // 표 안 [[이름\|별칭]]: 세로줄 앞 \ 는 이름이 아니다. 칸도 나뉘지 않는다
        assert_eq!(
            r("| 가 | 나 |\n| - | - |\n| [[책\\|읽을 책]] | [[A/책\\|b]] |"),
            "<div class=\"scroll\"><table><thead><tr><th>가</th><th>나</th></tr></thead><tbody><tr><td><a href=\"/item/1\">읽을 책</a></td><td><a href=\"/item/1\">b</a></td></tr></tbody></table></div>"
        );
        assert_eq!(wiki_names("[[책\\|별칭]] [[\\|x]]"), ["책"]);
        // 목차 글도 같은 규칙(이어진 곳을 아는 그리기에서)
        let heads = render_doc("## [[가/나]] 와 [[자료/책]]", Some(&w), false, false).1;
        assert_eq!(heads[0].text, "가/나 와 책");
        // 이어진 곳이 없는 이름은 찾아 열거나 새 노트로 가는 링크(링크를 그리는 화면에서만). 번호와 빈 이름은 글자
        assert_eq!(
            r("[[없는 이름#절|보임]]"),
            "<p><a class=\"wnew\" href=\"/open?name=%EC%97%86%EB%8A%94+%EC%9D%B4%EB%A6%84\">보임</a></p>"
        );
        assert_eq!(render("[[없는 이름]]", None, false, false, ""), "<p>없는 이름</p>");
        assert_eq!(wiki_leaf("a/b/ c "), Some("c".to_owned()));
        assert_eq!(wiki_leaf("a/"), None);
        assert_eq!(wiki_leaf("a"), None);
    }

    #[test]
    fn wiki_names_in_order_without_numbers_or_embeds() {
        assert_eq!(wiki_names("[[가]] [[ 나 |보임]] [[#7]] ![[그림.png]] [[가#절]] [[다\n]] [[라]]"), ["가", "나", "라"]);
        assert!(wiki_names("[[ ]] [[]] [x](y)").is_empty());
    }

    #[test]
    fn cut_url_stays_plain() {
        assert_eq!(render("보기 http://a.b/c", None, false, true, "..."), "<p>보기 http://a.b/c...</p>");
        assert_eq!(render("```\n코드", None, true, false, ""), "<pre><code></code></pre><p>코드</p>");
    }

    #[test]
    fn long_input_is_not_quadratic_blowup() {
        let many = ["*a ".repeat(40_000), "[a](b ".repeat(20_000), "`".repeat(100_000), "_a".repeat(50_000), "<http://".repeat(10_000)];
        let math = ["$a ".repeat(40_000), "$$a".repeat(40_000), "$".repeat(100_000), "$$\n".repeat(30_001), "$$\na\n".repeat(30_001)];
        for s in many.into_iter().chain(math) {
            assert!(!md(&s).is_empty());
        }
    }

    #[test]
    fn seam_pages_cut_between_blocks() {
        let cut = |text: &str, n: usize| -> Vec<String> {
            let c: Vec<char> = text.chars().collect();
            c.chunks(n).map(|p| p.iter().collect()).collect()
        };
        // 줄·낱말 가운데서 끊긴 쪽은 원래 자리 앞의 빈 줄 뒤로 옮긴다. 쪽 수는 그대로, 이으면 원문 그대로
        let text = format!("{}\n\n**굵게 끝까지 않습니다**\n\n| a | b |\n|---|---|\n| 1 | 2 |\n", "가".repeat(30));
        let raw = cut(&text, 40);
        let got = seam_pages(&raw);
        assert_eq!(got.len(), raw.len());
        assert_eq!(got.concat(), text);
        assert!(got.iter().skip(1).all(|p| p.starts_with("**") || p.starts_with("| a")), "{got:?}");
        // 빈 줄이 없는 긴 표: 줄 머리에서 끊고 다음 쪽에 표 머리 두 줄을 붙인다
        let rows: String = (1..=40).map(|i| format!("| {i} | x |\n")).collect();
        let table = format!("| a | b |\n|---|---|\n{rows}");
        let got = seam_pages(&cut(&table, 100));
        for p in &got[1..] {
            assert!(p.starts_with("| a | b |\n|---|---|\n| "), "{p:?}");
            assert!(!md(p).contains("<p>|"), "{p:?}");
        }
        // 코드 울타리 안의 빈 줄에서는 끊지 않는다
        let code = format!("{}\n\n```\n{}\n\n{}\n```\n", "a".repeat(5), "b".repeat(20), "c".repeat(20));
        let got = seam_pages(&cut(&code, 40));
        assert!(got[1].starts_with("```"), "{got:?}");
        // n 쪽은 1~n+1 쪽만으로 나눠도 같다(화면은 그만큼만 읽는다)
        let raw = cut(&table, 100);
        let all = seam_pages(&raw);
        for n in 0..raw.len() {
            assert_eq!(seam_pages(&raw[..(n + 2).min(raw.len())])[n], all[n], "{n}");
        }
        // 한 쪽이면 그대로
        assert_eq!(seam_pages(&["가".to_owned()]), ["가"]);
    }

    #[test]
    fn seam_pages_keep_heading_with_body_table_head_and_open_fence() {
        {
            let cut = |text: &str, n: usize| -> Vec<String> {
                let c: Vec<char> = text.chars().collect();
                c.chunks(n).map(|p| p.iter().collect()).collect()
            };
            // 정보 없는 울타리 코드가 여러 쪽에 걸쳐도 가운데 쪽의 「# 주석」 줄은 제목이 아니다(page_heads 는 쪽을 홀로 그린다)
            let code = format!("```\n{}# 안\n{}```\n", "a\n".repeat(3000), "b\n".repeat(3000));
            let pages = seam_pages(&cut(&code, 4000));
            assert!(pages.len() > 2);
            assert!(!page_heads(&pages, None).contains_key("안"), "{:?}", page_heads(&pages, None));
        }
        let cut = |text: &str, n: usize| -> Vec<String> {
            let c: Vec<char> = text.chars().collect();
            c.chunks(n).map(|p| p.iter().collect()).collect()
        };
        // 「제목 / 빈 줄 / 본문」: 제목 뒤 빈 줄이 아니라 제목 앞에서 끊어 제목과 본문이 함께 다음 쪽으로 간다
        let text = format!("{}\n\n## 절\n\n{}\n", "가".repeat(30), "나".repeat(30));
        let got = seam_pages(&cut(&text, 40));
        assert!(got[1].starts_with("## 절\n"), "{got:?}");
        assert_eq!(got.concat(), text);
        // 표 바로 위 '|' 든 줄: 그리는 쪽처럼 두 줄이 표 머리가 되는 첫 줄을 머리로 붙인다
        let rows: String = (1..=40).map(|i| format!("| {i} | x |\n")).collect();
        let table = format!("표 1 | 월별\n| a | b |\n|---|---|\n{rows}");
        for p in &seam_pages(&cut(&table, 100))[1..] {
            assert!(p.starts_with("| a | b |\n|---|---|\n| "), "{p:?}");
            assert!(!md(p).contains("<p>|"), "{p:?}");
        }
        // 위에 빈 줄이 없는 제목 줄도 블록 사이라 목록 가운데보다 먼저 고른다
        let list: String = (1..=20).map(|i| format!("- 항목 {i}\n")).collect();
        let text = format!("가\n## 절\n{list}");
        let got = seam_pages(&cut(&text, 60));
        assert!(got[1].starts_with("## 절\n"), "{got:?}");
        // 울타리 안 한 줄이 4천 자를 넘어 글자 자리로 자르면, 그 쪽에도 여는 울타리 줄을 붙인다
        let code = format!("```\n{}\n```\n", "x".repeat(9000));
        let got = seam_pages(&cut(&code, 5000));
        assert!(got[1].starts_with("```\nx"), "{:?}", &got[1][..10]);
        assert!(render_doc(&got[1], None, false, false).0.starts_with("<pre"));
        // 빈 줄 없는 긴 코드 안에서 끊으면 다음 쪽 앞에 여는 울타리 줄을 붙여 홀로 그린다.
        // 앞에 짧은 정보 없는 울타리가 있어도 뒤집히지 않는다
        let body: String = (1..=60).map(|i| format!("x = {i}\n")).collect();
        let code = format!("```\n짧음\n```\n```python\n{body}```\n");
        let got = seam_pages(&cut(&code, 200));
        for (k, p) in got.iter().enumerate().skip(1) {
            assert!(p.starts_with("```python\nx = "), "{k}: {p:?}");
            let html = render_doc(p, None, false, k + 1 < got.len()).0;
            assert!(html.starts_with("<pre") && !html.contains("<p>x ="), "{k}: {html}");
        }
    }

    #[test]
    fn heading_ids_skip_page_ids() {
        // 화면이 쓰는 id(되돌리기 알림 `undo` 등)와 겹치면 -2. 절 링크도 같은 곳으로 간다
        let (html, heads) = render_doc("## undo\n## undo\n## 할 일\n[[#undo]]", Some(&IndexMap::new()), false, false);
        assert_eq!(heads.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), ["undo-2", "undo-3", "할-일"]);
        assert!(html.contains(r##"<a href="#undo-2">"##), "{html}");
        assert_eq!(heading_frag("노트#i-check"), Some("i-check-2".to_owned()));
        assert_eq!(heading_frag("노트#ibody-12"), Some("ibody-12-2".to_owned()), "할 일 본문 칸 id");
    }

    #[test]
    fn title_line_hides_after_blank_lines_and_near_matches() {
        // 머리말을 뗀 볼트 노트는 맨 앞에 빈 줄이 남는다(#6241)
        assert_eq!(without_title_line("\n# 2026년 정산\n\n본문", "2026년 정산"), "\n\n\n본문");
        // 띄어쓰기·문장부호·이모지만 다른 것, 제목 앞 날짜만 다른 것
        assert_eq!(without_title_line("\n# AI 공부하기 : 이번 주 할 일\n본문", "AI 공부하기 이번 주 할 일"), "\n\n본문");
        assert_eq!(without_title_line("# A-1. 문의·예약 운영(CS)\n본문", "A-1. 문의·예약 운영 CS"), "\n본문");
        assert_eq!(without_title_line("\n# ☕ 카페 안내\n본문", "카페 안내"), "\n\n본문");
        assert_eq!(without_title_line("\n# 팀 코칭 회의\n본문", "2026-05-13 팀 코칭 회의"), "\n\n본문");
        // 한쪽이 더 길면, 날짜뿐인 제목이 다르면, 본문 가운데 제목이면 그대로
        assert_eq!(without_title_line("# 팀 코칭 회의 정리\n본문", "팀 코칭 회의"), "# 팀 코칭 회의 정리\n본문");
        assert_eq!(without_title_line("# 회의\n본문", "2026-05-13"), "# 회의\n본문");
        assert_eq!(without_title_line("# 2026-05-13\n본문", "2026-05-13"), "\n본문");
        assert_eq!(without_title_line("본문\n\n# 제목", "제목"), "본문\n\n# 제목");
        assert_eq!(title_key("2026.5.3 회의"), (Some([2026, 5, 3]), "회의".to_owned()));
        assert_eq!(title_key("2026년 정산"), (None, "2026년정산".to_owned()));
        // 둘 다 날짜가 있으면 날짜도 같아야 한다(숫자로 견줌)
        assert_eq!(without_title_line("# 2026-05-14 팀 코칭 회의\n본문", "2026-05-13 팀 코칭 회의"), "# 2026-05-14 팀 코칭 회의\n본문");
        assert_eq!(without_title_line("# 2026.5.13 팀 코칭 회의\n본문", "2026-05-13 팀 코칭 회의"), "\n본문");
        // 기호는 # 와 + 만 남는다
        assert_eq!(without_title_line("# C#\n본문", "C++"), "# C#\n본문");
        assert_eq!(without_title_line("# C# 메모\n본문", "C#  메모!"), "\n본문");
        // 다른 기호는 빠진다(본문 줄에만 ↔ 가 있어도 같은 제목)
        assert_eq!(without_title_line("# 서울 ↔ 부산\n본문", "서울 부산"), "\n본문");
        assert_eq!(without_title_line("# 🅰️ 계획\n본문", "계획"), "\n본문");
        assert_eq!(without_title_line("# ㈜가나 회의\n본문", "가나 회의"), "\n본문");
        // 홀로 선 \r 도 줄 끝이다(뒤 줄은 남는다)
        assert_eq!(without_title_line("# 제목\r- [ ] 할 일", "제목"), "\r- [ ] 할 일");
        assert_eq!(without_title_line("\r# 제목\r\n본문", "제목"), "\r\r\n본문");
    }
}
