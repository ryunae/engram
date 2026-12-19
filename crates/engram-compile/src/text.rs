//! 본문(마크다운)을 덩이로. 빈 줄이 아닌 줄 하나가 문단 하나다(스크리브너 내보내기와 같다).
//!
//! 각주: 본문의 `[^이름]` 이 자리이고 `[^이름]: 글` 한 줄이 풀이다. 풀이는 같은 글(본문 하나) 안에서만 찾고 한 줄뿐이다.
//! 풀이가 없는 자리와 부르는 곳이 없는 풀이는 글자 그대로 둔다. 같은 이름을 두 번 부르면 각주도 둘이다.

use std::collections::HashMap;

use crate::{Book, Part};

/// 서식이 같은 글자 묶음.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    /// 각주 자리면 그 각주의 글이고, 이때 `text` 는 비어 있다. 번호는 파일을 쓰는 쪽이 나온 차례대로 매긴다.
    pub note: Option<Vec<Run>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// 원고 이름. 맨 앞에 한 번.
    Title(String),
    /// 제목 줄. `level` 은 1부터 3까지이고, `fresh` 면 새 쪽에서 시작한다.
    Heading {
        level: u8,
        text: String,
        fresh: bool,
    },
    Para(Vec<Run>),
    /// 본문의 빈 줄 묶음. `lines` 는 빈 줄 수다. txt 는 그대로 내고, 나머지는 둘 이상일 때만 한 줄을 비운다.
    Blank {
        lines: usize,
    },
    /// 장면 나눔. 가운데 `* * *` 한 줄.
    Break,
}

/// 장면 나눔 줄인가: `---`, `***`, `___`, `* * *` 처럼 같은 표시 셋 이상뿐인 줄.
fn rule(line: &str) -> bool {
    let marks: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    marks.len() >= 3 && matches!(marks[0], '-' | '*' | '_') && marks.iter().all(|c| *c == marks[0])
}

/// `# 제목` 이면 (단계, 제목).
fn heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    let rest = &line[hashes..];
    ((1..=6).contains(&hashes) && rest.starts_with(' ')).then(|| (hashes as u8, rest.trim().trim_end_matches('#').trim_end()))
}

/// 한 줄을 서식 묶음으로. 별 1~3개가 열고 같은 수가 닫을 때만 서식이다. 여는 별 뒤와 닫는 별 앞은 공백이 아니어야 한다.
/// `\*` 는 별 글자다.
pub fn runs(line: &str) -> Vec<Run> {
    let c: Vec<char> = line.chars().collect();
    let stars = |at: usize| c[at..].iter().take_while(|x| **x == '*').count();
    let mut out: Vec<Run> = Vec::new();
    let mut push = |text: String, n: usize| {
        if !text.is_empty() {
            out.push(Run { text, bold: n >= 2, italic: n == 1 || n == 3, note: None });
        }
    };
    let (mut plain, mut i) = (String::new(), 0);
    while i < c.len() {
        if c[i] == '\\' && c.get(i + 1) == Some(&'*') {
            plain.push('*');
            i += 2;
            continue;
        }
        let n = if c[i] == '*' { stars(i) } else { 0 };
        if (1..=3).contains(&n) && c.get(i + n).is_some_and(|x| !x.is_whitespace()) {
            // 닫는 자리: 같은 수의 별이고 그 앞이 공백이 아니다
            let mut j = i + n + 1;
            let close = loop {
                match c.get(j) {
                    None => break None,
                    Some('*') => {
                        let m = stars(j);
                        if m == n && !c[j - 1].is_whitespace() {
                            break Some(j);
                        }
                        j += m;
                    }
                    Some(_) => j += 1,
                }
            };
            if let Some(j) = close {
                push(std::mem::take(&mut plain), 0);
                push(c[i + n..j].iter().collect::<String>().replace("\\*", "*"), n);
                i = j + n;
                continue;
            }
        }
        plain.extend(&c[i..i + n.max(1)]);
        i += n.max(1);
    }
    push(plain, 0);
    out
}

/// 각주 풀이 줄 `[^이름]: 글` 이면 (이름, 글).
fn note_def(line: &str) -> Option<(&str, &str)> {
    let (name, text) = line.strip_prefix("[^")?.split_once("]:")?;
    (!name.is_empty() && !name.contains(|c: char| c.is_whitespace() || c == '[' || c == ']')).then(|| (name, text.trim()))
}

/// 묶음 안의 `[^이름]` 을 각주 자리로 바꾼다. 풀이(`defs`)에 없는 이름은 글자 그대로 둔다.
fn with_notes(line: Vec<Run>, defs: &HashMap<&str, &str>) -> Vec<Run> {
    let mut out = Vec::new();
    for r in line {
        let (mut rest, mut from) = (r.text.as_str(), 0);
        while let Some(open) = rest[from..].find("[^").map(|i| i + from) {
            let name = open + 2;
            let Some((len, def)) = rest[name..].find(']').and_then(|n| defs.get(&rest[name..name + n]).map(|d| (n, *d))) else {
                from = name;
                continue;
            };
            if open > 0 {
                out.push(Run { text: rest[..open].to_owned(), bold: r.bold, italic: r.italic, note: None });
            }
            out.push(Run { text: String::new(), bold: false, italic: false, note: Some(runs(def)) });
            (rest, from) = (&rest[name + len + 1..], 0);
        }
        if !rest.is_empty() {
            out.push(Run { text: rest.to_owned(), bold: r.bold, italic: r.italic, note: None });
        }
    }
    out
}

/// 본문 하나를 덩이로. 본문 안 제목 줄은 그 글의 제목보다 한 단계 아래부터다. `notes` 가 아니면 각주 표시를 글자 그대로 둔다.
fn body(md: &str, under: u8, notes: bool, out: &mut Vec<Block>) {
    let mut defs: HashMap<&str, &str> = HashMap::new();
    if notes {
        for (name, text) in md.lines().filter_map(|l| note_def(l.trim())) {
            defs.entry(name).or_insert(text);
        }
        // 부르는 곳이 없는 풀이는 버리지 않고 문단으로 남긴다
        defs.retain(|name, _| md.lines().any(|l| note_def(l.trim()).is_none() && l.contains(&format!("[^{name}]"))));
    }
    let mut blank: usize = 0;
    let mut any = false;
    for line in md.lines() {
        let line = line.trim();
        if line.is_empty() {
            blank += 1;
            continue;
        }
        if note_def(line).is_some_and(|(name, _)| defs.contains_key(name)) {
            // 풀이 줄은 없던 줄로 친다. 앞뒤 빈 줄이 합쳐져 한 줄이 비지 않게 하나를 던다
            blank = blank.saturating_sub(1);
            continue;
        }
        if any && blank > 0 {
            out.push(Block::Blank { lines: blank });
        }
        (blank, any) = (0, true);
        if rule(line) {
            out.push(Block::Break);
        } else if let Some((level, text)) = heading(line) {
            out.push(Block::Heading { level: (under + level).min(3), text: text.to_owned(), fresh: false });
        } else {
            out.push(Block::Para(with_notes(runs(line), &defs)));
        }
    }
}

fn part(p: &Part, top: usize, notes: bool, out: &mut Vec<Block>) {
    let level = (p.depth.saturating_sub(top) + 1).min(3) as u8;
    match p.heading.as_deref().map(str::trim).filter(|h| !h.is_empty()) {
        Some(h) => {
            let fresh = level == 1 && out.iter().any(|b| !matches!(b, Block::Title(_)));
            out.push(Block::Heading { level, text: h.to_owned(), fresh });
        }
        // 제목 없이 이어지는 글(장면)은 앞 글과 빈 줄로 나눈다. 제목 바로 아래 첫 글은 그냥 잇는다
        None if matches!(out.last(), Some(Block::Para(_))) && !p.body.trim().is_empty() => out.push(Block::Blank { lines: 2 }),
        None => {}
    }
    body(&p.body, if p.heading.is_some() { level } else { level.saturating_sub(1) }, notes, out);
}

/// 원고 전체를 덩이로. 가장 얕은 글의 제목이 1단계이고, 1단계 제목은 앞에 글이 있으면 새 쪽에서 시작한다.
/// `notes` 면 각주를 읽는다(txt 는 읽지 않고 원문 그대로 낸다).
pub fn blocks(book: &Book, notes: bool) -> Vec<Block> {
    let mut out = Vec::new();
    if !book.title.trim().is_empty() {
        out.push(Block::Title(book.title.trim().to_owned()));
    }
    let top = book.parts.iter().map(|p| p.depth).min().unwrap_or(1);
    for p in &book.parts {
        part(p, top, notes, &mut out);
    }
    out
}

/// 묶음의 글자만.
pub fn plain(runs: &[Run]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, bold: bool, italic: bool) -> Run {
        Run { text: text.to_owned(), bold, italic, note: None }
    }

    #[test]
    fn test_runs_mark_bold_and_italic() {
        assert_eq!(runs("그는 **크게** 웃었다."), [run("그는 ", false, false), run("크게", true, false), run(" 웃었다.", false, false)]);
        assert_eq!(runs("*속으로* ***정말***"), [run("속으로", false, true), run(" ", false, false), run("정말", true, true)]);
    }

    #[test]
    fn test_runs_leave_loose_stars_as_text() {
        assert_eq!(runs("2 * 3 * 4"), [run("2 * 3 * 4", false, false)]);
        assert_eq!(runs("별 **하나"), [run("별 **하나", false, false)]);
        assert_eq!(runs("\\*주석\\*"), [run("*주석*", false, false)]);
    }

    #[test]
    fn test_blocks_split_lines_rules_and_headings() {
        let book = Book {
            title: "달의 뒷면".to_owned(),
            parts: vec![
                Part {
                    heading: Some("1화 시작".to_owned()), depth: 1, body: "첫 줄.\n둘째 줄.\n\n\n---\n# 안쪽 제목\n끝.".to_owned()
                },
                Part { heading: Some("2화".to_owned()), depth: 1, body: String::new() },
            ],
        };
        let p = |t: &str| Block::Para(vec![run(t, false, false)]);
        assert_eq!(
            blocks(&book, true),
            [
                Block::Title("달의 뒷면".to_owned()),
                Block::Heading { level: 1, text: "1화 시작".to_owned(), fresh: false },
                p("첫 줄."),
                p("둘째 줄."),
                Block::Blank { lines: 2 },
                Block::Break,
                Block::Heading { level: 2, text: "안쪽 제목".to_owned(), fresh: false },
                p("끝."),
                Block::Heading { level: 1, text: "2화".to_owned(), fresh: true },
            ]
        );
    }

    #[test]
    fn test_scenes_without_heading_are_parted_by_blank() {
        let scene = |b: &str| Part { heading: None, depth: 2, body: b.to_owned() };
        let book = Book {
            title: String::new(),
            parts: vec![Part { heading: Some("1장".to_owned()), depth: 1, body: String::new() }, scene("가."), scene("나.")],
        };
        let p = |t: &str| Block::Para(vec![run(t, false, false)]);
        assert_eq!(
            blocks(&book, true),
            [Block::Heading { level: 1, text: "1장".to_owned(), fresh: false }, p("가."), Block::Blank { lines: 2 }, p("나.")]
        );
    }

    #[test]
    fn test_notes_become_runs_and_their_lines_go_away() {
        let book = |b: &str| Book { title: String::new(), parts: vec![Part { heading: None, depth: 1, body: b.to_owned() }] };
        let note = |t: &str| Run { text: String::new(), bold: false, italic: false, note: Some(vec![run(t, false, false)]) };
        let p = |t: &str| Block::Para(vec![run(t, false, false)]);
        let md = "달[^1]은 **낮게[^달]** 떴다[^없음].\n\n[^1]: 첫 풀이.\n[^달]: 둘째.\n[^안 부름]: 남는다.\n[^x]: 이것도.\n\n끝.";
        assert_eq!(
            blocks(&book(md), true),
            [
                Block::Para(vec![
                    run("달", false, false),
                    note("첫 풀이."),
                    run("은 ", false, false),
                    run("낮게", true, false),
                    note("둘째."),
                    run(" 떴다[^없음].", false, false),
                ]),
                // 부르는 곳이 없는 풀이는 문단으로 남는다
                p("[^안 부름]: 남는다."),
                p("[^x]: 이것도."),
                Block::Blank { lines: 1 },
                p("끝."),
            ]
        );
        // 각주를 읽지 않으면 모두 글자 그대로다
        assert_eq!(blocks(&book("가[^1].\n\n[^1]: 풀이."), false), [p("가[^1]."), Block::Blank { lines: 1 }, p("[^1]: 풀이.")]);
    }
}
