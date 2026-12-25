//! 값 다루기. `d["k"]` 에 키가 없으면 `Stop::Crash` 로 올라가 답 없이 연결을 끊는다.
//! 화면 밖 크레이트도 쓰는 부분은 `engram-base` 의 `v` 다. 여기는 그것에 화면 쪽 도우미(HTML 글자 바꾸기 등)를 더한다.

pub use engram_base::v::*;

/// `html.escape`. 본문 변환기(`engram-mdhtml`)와 같은 것을 쓴다.
pub use engram_mdhtml::e;

/// `html.escape(d[k])`. 글이 아니면 끊는다.
pub fn es(d: &Value, k: &str) -> R<String> {
    Ok(e(s_of(at(d, k)?)?))
}

/// `int(d[k])` 를 글자로.
pub fn id_of(d: &Value, k: &str) -> R<String> {
    int_of(at(d, k)?)
}

/// `str.translate(EXPLICIT_BIDI)`. U+202A..U+202E, U+2066..U+2069 를 지운다.
pub fn no_bidi(s: &str) -> String {
    s.chars().filter(|c| !matches!(*c as u32, 0x202A..=0x202E | 0x2066..=0x2069)).collect()
}

/// `common.visible`.
pub fn visible(s: &str) -> bool {
    s.chars().any(|c| engram_core::lnps(c) && !matches!(c, '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}' | '\u{2800}'))
}

/// `urllib.parse.quote(s, safe=...)`. `_.-~` 와 영숫자는 그대로다.
pub fn quote(s: &str, safe: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"_.-~".contains(&b) || safe.as_bytes().contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `sum`, `len` 같은 데서 쓰는 글자 수.
pub fn chars(s: &str) -> usize {
    s.chars().count()
}
