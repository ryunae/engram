//! 글자만. UTF-8 이고 맨 앞에 BOM 을 둔다(윈도우의 옛 프로그램이 한글을 깨뜨리지 않게). 본문의 빈 줄은 그대로 둔다.

use crate::text::{Block, plain};

pub fn write(blocks: &[Block]) -> Vec<u8> {
    let mut out = String::from("\u{feff}");
    // 지금 끝에 붙어 있는 줄바꿈 수를 `n` 개로 맞춘다(맨 앞에서는 아무것도 넣지 않는다)
    let gap = |out: &mut String, n: usize| {
        if out.len() > 3 {
            let have = out.bytes().rev().take_while(|b| *b == b'\n').count();
            out.extend(std::iter::repeat_n('\n', n.saturating_sub(have)));
        }
    };
    for b in blocks {
        match b {
            Block::Title(t) => {
                out.push_str(t);
                out.push_str("\n\n");
            }
            Block::Heading { text, .. } => {
                gap(&mut out, 3);
                out.push_str(text);
                out.push_str("\n\n");
            }
            Block::Para(runs) => {
                out.push_str(&plain(runs));
                out.push('\n');
            }
            Block::Blank { lines } => gap(&mut out, lines + 1),
            Block::Break => {
                gap(&mut out, 2);
                out.push_str("* * *\n\n");
            }
        }
    }
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use crate::{Book, Format, Part, compile};

    #[test]
    fn test_txt_keeps_blank_lines_and_drops_marks() {
        let book = Book {
            title: "책".to_owned(),
            parts: vec![
                Part { heading: Some("1화".to_owned()), depth: 1, body: "가 **나**.\n\n다.\n***\n라.".to_owned() },
                Part { heading: Some("2화".to_owned()), depth: 1, body: "마.".to_owned() },
            ],
        };
        let got = String::from_utf8(compile(&book, Format::Txt).unwrap()).unwrap();
        assert_eq!(got, "\u{feff}책\n\n\n1화\n\n가 나.\n\n다.\n\n* * *\n\n라.\n\n\n2화\n\n마.\n");
    }
}
