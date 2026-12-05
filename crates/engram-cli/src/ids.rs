//! 코어 명령과 모듈 명령이 함께 쓰는 것: 저장소 이름, 요청 키, 이름표, API 부르기 꼴.

use std::fs::File;
use std::io::Read;
use std::sync::LazyLock;

use engram_core::json::Value;
use engram_core::py;
use regex::Regex;

use crate::Stop;

pub use engram_core::{fresh_actor, tool_actor};

// re.I 의 [A-Z] 는 ı 와 İ 도 받는다. 그래서 둘을 적어 둔다. \s 는 \x1c~\x1f 까지다
static GITHUB: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)^(?:https?://(?:[^@/\s\x1c-\x1f]+@)?(?:www\.)?github\.com/|ssh://git@github\.com(?::\d+)?/|git@github\.com:)",
        r"([A-Za-z0-9._\x{130}\x{131}-]+)/([A-Za-z0-9._\x{130}\x{131}-]+?)(?:\.git)?/?$"
    ))
    .expect("고정 패턴")
});

pub fn repo_name(url: &str) -> Option<String> {
    let c = GITHUB.captures(py::strip(url))?;
    Some(format!("{}/{}", &c[1], &c[2]).to_lowercase())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn uuid4() -> String {
    let mut b = [0u8; 16];
    File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("/dev/urandom");
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex(&b);
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

pub type Api<'a> = dyn FnMut(&str, &str, Option<Vec<u8>>) -> Result<Value, Stop> + 'a;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_names() {
        let at = "@github.com";
        for url in [
            format!("git{at}:o/n.git"),
            "https://github.com/o/n.git".to_owned(),
            "https://github.com/o/n".to_owned(),
            format!("ssh://git{at}/o/n.git"),
            format!("https://x{at}/o/n\n"),
            "https://github.com/O/N.git".to_owned(),
            "https://www.github.com/o/n/".to_owned(),
            format!("ssh://git{at}:22/o/n"),
        ] {
            assert_eq!(repo_name(&url).as_deref(), Some("o/n"), "{url}");
        }
        for url in ["", "https://example.test/o/n", "not a url", "https://github.com/o", "https://github.com/o/n/x"] {
            assert_eq!(repo_name(url), None, "{url}");
        }
        assert_eq!(repo_name("https://github.com/o/n.git.git").as_deref(), Some("o/n.git"));
    }

    #[test]
    fn uuid_shape() {
        let u = uuid4();
        assert_eq!((u.len(), &u[14..15]), (36, "4"));
        assert!(matches!(&u[19..20], "8" | "9" | "a" | "b"));
    }
}
