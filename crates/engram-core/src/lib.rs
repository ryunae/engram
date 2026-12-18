//! 실행 파일들이 함께 쓰는 것. 공백, 줄, 숫자, JSON 의 뜻을 한 곳에 두어 바이트까지 같게 한다.

pub mod agent_conf;
pub mod config;
pub mod json;
pub mod module;
#[cfg(feature = "db")]
pub mod pg;
pub mod proc;
pub mod py;
pub mod pyos;
mod unidata;
pub use engram_url as url;

use std::path::{Path, PathBuf};

use unicode_normalization::UnicodeNormalization;

pub const TRIAGE_TAG: &str = "확인필요";
pub const NO_PROJECT: &str = "(없음)";
pub const INBOX: &str = "인박스";
pub const ROUTINE: &str = "루틴";
pub const CHECKED: &str = "했음";

fn in_table(table: &[(u32, u32)], c: char) -> bool {
    let cp = c as u32;
    table
        .binary_search_by(|&(a, b)| {
            if cp < a {
                std::cmp::Ordering::Greater
            } else if cp > b {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// 숨은 글자인지(`unidata::HIDDEN`). Cs 는 Rust 글자에 없다.
pub fn hidden(c: char) -> bool {
    in_table(unidata::HIDDEN, c)
}

/// `unicodedata.category(c)[0] in "LNPS"`.
pub fn lnps(c: char) -> bool {
    in_table(unidata::LNPS, c)
}

/// `str.isprintable` 한 글자.
pub fn printable(c: char) -> bool {
    !in_table(unidata::UNPRINTABLE, c)
}

/// `unicodedata.decimal`.
pub fn decimal(c: char) -> Option<u32> {
    let cp = c as u32;
    let at = unidata::ZEROS.partition_point(|&z| z <= cp);
    let zero = *unidata::ZEROS.get(at.checked_sub(1)?)?;
    (cp - zero < 10).then_some(cp - zero)
}

pub fn nfc(s: &str) -> String {
    s.nfc().collect()
}

pub fn fold(s: &str) -> String {
    py::split(&nfc(s)).join(" ")
}

pub fn norm_name(s: &str) -> String {
    fold(s).to_lowercase()
}

/// 도구가 넣어 주는 세션으로 이름표를 정한다. Grok Build는 Claude 설정을 같이 읽으므로 GROK_SESSION_ID가 먼저다.
/// CLI 와 작업판 훅이 같이 쓴다. 둘이 어긋나면 훅이 CLI 가 잡은 일을 못 찾는다.
pub fn tool_actor() -> Option<&'static str> {
    let set = |k: &str| std::env::var(k).is_ok_and(|v| !v.is_empty());
    [("GROK_SESSION_ID", "grok-build"), ("CLAUDE_CODE_SESSION_ID", "claude-code"), ("CODEX_SESSION_ID", "codex")]
        .into_iter()
        .find_map(|(k, who)| set(k).then_some(who))
}

/// 앞으로 넣는 기록의 이름표. devbot은 쓰지 않는다. 이미 저장된 행은 바꾸지 않는다.
pub fn fresh_actor(name: &str) -> String {
    if name != "devbot" { name.to_owned() } else { tool_actor().unwrap_or("grokbot").to_owned() }
}

/// 세션 글자 규칙 `[A-Za-z0-9._-]{1,64}`.
pub fn session_ok(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

pub fn home() -> Option<PathBuf> {
    std::env::home_dir()
}

/// `os.path.expanduser`.
pub fn expand(p: &str) -> PathBuf {
    let Some(rest) = p.strip_prefix('~') else { return p.into() };
    let cut = rest.find('/').unwrap_or(rest.len());
    let (name, tail) = rest.split_at(cut);
    let base = if name.is_empty() { home() } else { user_home(name) };
    let Some(base) = base else { return p.into() };
    let base = base.to_string_lossy();
    let joined = format!("{}{tail}", base.trim_end_matches('/'));
    if joined.is_empty() { "/".into() } else { joined.into() }
}

fn user_home(name: &str) -> Option<PathBuf> {
    use std::ffi::{CStr, CString, OsStr};
    use std::os::unix::ffi::OsStrExt;
    let name = CString::new(name).ok()?;
    // getpwnam 의 돌려준 값은 다음 호출까지 유효하다. 바로 복사한다.
    unsafe {
        let pw = libc::getpwnam(name.as_ptr());
        if pw.is_null() {
            return None;
        }
        Some(Path::new(OsStr::from_bytes(CStr::from_ptr((*pw).pw_dir).to_bytes())).to_path_buf())
    }
}

fn local_tm() -> libc::tm {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        tm
    }
}

/// `date.today().isoformat()`. KST 고정이 아니라 시스템 시간대다.
pub fn today() -> String {
    let t = local_tm();
    format!("{:04}-{:02}-{:02}", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday)
}

/// `time.strftime('%Y-%m-%dT%H:%M:%S')`.
pub fn local_stamp() -> String {
    let t = local_tm();
    format!("{}T{:02}:{:02}:{:02}", today(), t.tm_hour, t.tm_min, t.tm_sec)
}

/// `time.strftime('%z')`.
pub fn local_zone() -> String {
    let off = local_tm().tm_gmtoff;
    format!("{}{:02}{:02}", if off < 0 { '-' } else { '+' }, off.abs() / 3600, off.abs() % 3600 / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_and_decimal() {
        assert!(hidden('\u{202e}') && hidden('\n') && hidden('\u{e0001}') && !hidden('가'));
        assert_eq!((decimal('٣'), decimal('9'), decimal('a')), (Some(3), Some(9), None));
    }

    #[test]
    fn names_fold_like_python() {
        assert_eq!(norm_name("YOGA\u{3000}\u{2003}FLOW"), "yoga flow");
        assert_eq!(norm_name("\u{1c}a\u{a0}b "), "a b");
        assert_eq!(fold("e\u{301}"), "é");
    }

    #[test]
    fn sessions() {
        assert!(session_ok("abc-123.x_Y") && !session_ok("") && !session_ok("a b") && !session_ok(&"x".repeat(65)) && !session_ok("가"));
    }

    #[test]
    fn expand_uses_home() {
        assert_eq!(expand("/a/b"), PathBuf::from("/a/b"));
        assert_eq!(expand("no~tilde"), PathBuf::from("no~tilde"));
        assert!(expand("~/x").to_string_lossy().ends_with("/x"));
    }
}
