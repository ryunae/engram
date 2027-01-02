//! 본문 그림(`/img/번호`)의 자리 잡기. 그림이 오기 전에도 같은 비율과 높이로 자리를 비워 두려고 가로세로를 글에 적는다(`data-w`, `data-h`).
//! 크기는 바이트의 머리에서 읽고 이 프로세스가 기억한다(번호의 바이트는 바뀌지 않는다). 그림을 내주거나 올릴 때 알게 되고,
//! 처음 여는 글이라 모르는 그림은 한 화면에 [`AHEAD`] 장까지만 미리 읽어 잰다. 스타일은 화면 글(motion.js)이 붙인다: 글에 style 은 CSP 가 막는다.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

/// 한 화면을 만들며 크기를 재려고 읽는 그림 수. 나머지는 브라우저가 받아 갈 때 알게 된다.
const AHEAD: usize = 3;
const TAG: &str = r#"<img src="/img/"#;

/// 가로, 세로.
type Size = (u32, u32);

/// 번호 -> 가로세로. 읽지 못한 그림은 `None` 으로 두어 화면을 열 때마다 다시 묻지 않는다.
static KNOWN: LazyLock<Mutex<HashMap<String, Option<Size>>>> = LazyLock::new(Mutex::default);

/// 그림 바이트에서 크기를 읽어 기억한다.
pub fn learn(id: &str, bytes: &[u8]) {
    let size = size(bytes);
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_owned(), size);
}

/// 화면 글의 그림마다 아는 크기를 적는다. `read` 는 번호로 바이트를 받는 일이고 모르는 그림에만 부른다.
pub fn sized(html: String, mut read: impl FnMut(&str) -> Option<Vec<u8>>) -> String {
    if !html.contains(TAG) {
        return html;
    }
    let mut left = AHEAD;
    let mut out = String::with_capacity(html.len() + 256);
    let mut rest = html.as_str();
    while let Some(at) = rest.find(TAG) {
        let from = at + TAG.len();
        let id = &rest[from..from + rest[from..].bytes().take_while(u8::is_ascii_digit).count()];
        let end = from + id.len();
        out += &rest[..end];
        rest = &rest[end..];
        let Some(tail) = rest.strip_prefix('"') else { continue };
        let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner).get(id).copied();
        let mut seen = known();
        if seen.is_none() && left > 0 {
            left -= 1;
            learn(id, &read(id).unwrap_or_default());
            seen = known();
        }
        out.push('"');
        if let Some(Some((w, h))) = seen {
            out += &format!(r#" data-w="{w}" data-h="{h}""#);
        }
        rest = tail;
    }
    out + rest
}

/// PNG, GIF, WebP, JPEG 머리의 가로세로. JPEG 은 돌려 보이라는 표시(EXIF 방향 5~8)면 가로세로를 바꾼다. 모르면 `None`.
fn size(b: &[u8]) -> Option<Size> {
    let le = |at: usize, n: usize| Some(b.get(at..at + n)?.iter().rev().fold(0, |x, &y| x << 8 | u32::from(y)));
    let be = |at: usize, n: usize| Some(b.get(at..at + n)?.iter().fold(0, |x, &y| x << 8 | u32::from(y)));
    let (w, h) = if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        (be(16, 4)?, be(20, 4)?)
    } else if b.starts_with(b"GIF8") {
        (le(6, 2)?, le(8, 2)?)
    } else if b.starts_with(b"RIFF") && b.get(8..12)? == b"WEBP" {
        match b.get(12..16)? {
            b"VP8 " => (le(26, 2)? & 0x3fff, le(28, 2)? & 0x3fff),
            b"VP8L" => (1 + (le(21, 4)? & 0x3fff), 1 + (le(21, 4)? >> 14 & 0x3fff)),
            b"VP8X" => (1 + le(24, 3)?, 1 + le(27, 3)?),
            _ => return None,
        }
    } else if b.starts_with(b"\xff\xd8") {
        jpeg(b)?
    } else {
        return None;
    };
    (w > 0 && h > 0).then_some((w, h))
}

fn jpeg(b: &[u8]) -> Option<Size> {
    let two = |at: usize| Some(usize::from(*b.get(at)?) << 8 | usize::from(*b.get(at + 1)?));
    let (mut at, mut turned) = (2, false);
    loop {
        if *b.get(at)? != 0xff {
            return None;
        }
        let kind = *b.get(at + 1)?;
        match kind {
            0xff => at += 1,
            0x01 | 0xd0..=0xd8 => at += 2,
            // 크기를 적은 조각(SOF). C4, C8, CC 는 다른 것이다
            0xc0..=0xcf if !matches!(kind, 0xc4 | 0xc8 | 0xcc) => {
                let (h, w) = (two(at + 5)? as u32, two(at + 7)? as u32);
                return Some(if turned { (h, w) } else { (w, h) });
            }
            0xd9 | 0xda => return None,
            _ => {
                let end = at + 2 + two(at + 2)?;
                if kind == 0xe1 {
                    turned |= b.get(at + 4..end).and_then(turns).is_some_and(|o| (5..=8).contains(&o));
                }
                at = end;
            }
        }
    }
}

/// EXIF 조각의 방향 값(0x0112).
fn turns(b: &[u8]) -> Option<u32> {
    let t = b.strip_prefix(b"Exif\0\0")?;
    let little = t.starts_with(b"II");
    let num = |at: usize, n: usize| {
        let s = t.get(at..at.checked_add(n)?)?;
        let add = |x: u32, y: &u8| x << 8 | u32::from(*y);
        Some(if little { s.iter().rev().fold(0, add) } else { s.iter().fold(0, add) })
    };
    let dir = num(4, 4)? as usize;
    (0..num(dir, 2)? as usize).map(|n| dir + 2 + 12 * n).find(|&at| num(at, 2) == Some(0x0112)).and_then(|at| num(at + 8, 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &w.to_be_bytes(), &h.to_be_bytes()].concat()
    }

    /// 방향 표시가 붙은 JPEG 머리(가로 400, 세로 300).
    fn jpg(turn: u8) -> Vec<u8> {
        let exif = [b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".as_slice(), &[turn], b"\0\0\0\0\0\0"].concat();
        let len = (exif.len() as u16 + 2).to_be_bytes();
        [b"\xff\xd8\xff\xe1".as_slice(), &len, &exif, b"\xff\xdb\0\x03\0\xff\xc2\0\x11\x08\x01\x2c\x01\x90\x03"].concat()
    }

    #[test]
    fn reads_the_size_from_each_kind_of_header() {
        assert_eq!(size(&png(1200, 800)), Some((1200, 800)));
        assert_eq!(size(b"GIF89a\x40\x01\xf0\0"), Some((320, 240)));
        assert_eq!(size(b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0\0\0\0\x9d\x01\x2a\x40\x01\xf0\0"), Some((320, 240)));
        assert_eq!(size(b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2f\x3f\xc1\x3b\0"), Some((320, 240)));
        assert_eq!(size(b"RIFF\0\0\0\0WEBPVP8X\0\0\0\0\0\0\0\0\x3f\x01\0\xef\0\0"), Some((320, 240)));
        assert_eq!(size(&jpg(1)), Some((400, 300)));
        assert_eq!(size(&jpg(6)), Some((300, 400)), "돌려 보이는 사진은 가로세로가 바뀐다");
        for bad in [b"".as_slice(), b"\xff\xd8", b"\xff\xd8\xff\xe1\xff\xff", b"<svg>", b"\x89PNG\r\n\x1a\n\0\0", &png(0, 9)] {
            assert_eq!(size(bad), None);
        }
    }

    #[test]
    fn writes_known_sizes_and_reads_only_a_few_unknown_ones() {
        let img = |n: u32| format!(r#"<img src="/img/90000{n}" alt="그림" loading="lazy">"#);
        let page: String = (1..=5).map(img).collect();
        learn("900001", &png(30, 20));
        let mut asked = Vec::new();
        let got = sized(format!("가{page}나"), |id| {
            asked.push(id.to_owned());
            (id != "900003").then(|| png(40, 10))
        });
        assert_eq!(asked, ["900002", "900003", "900004"]);
        assert!(got.starts_with(r#"가<img src="/img/900001" data-w="30" data-h="20" alt="그림" loading="lazy">"#), "{got}");
        assert!(got.contains(r#""/img/900002" data-w="40" data-h="10" "#) && got.contains(r#""/img/900003" alt"#), "{got}");
        assert!(got.ends_with(r#"<img src="/img/900005" alt="그림" loading="lazy">나"#), "{got}");
        // 읽지 못한 그림을 화면마다 다시 묻지 않는다
        assert_eq!(sized(img(3), |_| panic!("다시 물음")), img(3));
        assert_eq!(sized("글의 <img src=\"/img/x\">".to_owned(), |_| panic!("번호가 아님")), "글의 <img src=\"/img/x\">");
    }
}
