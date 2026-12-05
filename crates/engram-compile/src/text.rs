//! 본문(마크다운)을 덩이로. 빈 줄이 아닌 줄 하나가 문단 하나다(스크리브너 내보내기와 같다).

use crate::{Book, Part};

/// 서식이 같은 글자 묶음.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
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
            out.push(Run { text, bold: n >= 2, italic: n == 1 || n == 3 });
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

/// 본문 하나를 덩이로. 본문 안 제목 줄은 그 글의 제목보다 한 단계 아래부터다.
fn body(md: &str, under: u8, out: &mut Vec<Block>) {
    let mut blank = 0;
    let mut any = false;
    for line in md.lines() {
        let line = line.trim();
        if line.is_empty() {
            blank += 1;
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
            out.push(Block::Para(runs(line)));
        }
    }
}

fn part(p: &Part, top: usize, out: &mut Vec<Block>) {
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
    body(&p.body, if p.heading.is_some() { level } else { level.saturating_sub(1) }, out);
}

/// 원고 전체를 덩이로. 가장 얕은 글의 제목이 1단계이고, 1단계 제목은 앞에 글이 있으면 새 쪽에서 시작한다.
pub fn blocks(book: &Book) -> Vec<Block> {
    let mut out = Vec::new();
    if !book.title.trim().is_empty() {
        out.push(Block::Title(book.title.trim().to_owned()));
    }
    let top = book.parts.iter().map(|p| p.depth).min().unwrap_or(1);
    for p in &book.parts {
        part(p, top, &mut out);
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
        Run { text: text.to_owned(), bold, italic }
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
            blocks(&book),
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
            blocks(&book),
            [Block::Heading { level: 1, text: "1장".to_owned(), fresh: false }, p("가."), Block::Blank { lines: 2 }, p("나.")]
        );
    }
}
