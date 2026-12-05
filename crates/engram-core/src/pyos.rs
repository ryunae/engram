//! `OSError` 글과 `pathlib` 경로 글. 운영 도구의 오류 줄이 이 글을 그대로 싣는다.

use std::io;
use std::path::Path;

use crate::json::Value;
use crate::py;

/// 예외 하나. 출력에는 `{type(e).__name__}: {e}` 로 실린다.
#[derive(Debug)]
pub struct PyErr {
    pub name: String,
    pub text: String,
}

impl std::fmt::Display for PyErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.name, self.text)
    }
}

/// `repr(str(path))`.
pub fn repr_path(p: &Path) -> String {
    py::repr(&Value::str(p.to_string_lossy()))
}

fn os_name(errno: i32) -> &'static str {
    match errno {
        libc::EAGAIN | libc::EALREADY | libc::EINPROGRESS => "BlockingIOError",
        libc::ECHILD => "ChildProcessError",
        libc::EPIPE | libc::ESHUTDOWN => "BrokenPipeError",
        libc::ECONNABORTED => "ConnectionAbortedError",
        libc::ECONNREFUSED => "ConnectionRefusedError",
        libc::ECONNRESET => "ConnectionResetError",
        libc::EEXIST => "FileExistsError",
        libc::ENOENT => "FileNotFoundError",
        libc::EISDIR => "IsADirectoryError",
        libc::ENOTDIR => "NotADirectoryError",
        libc::EINTR => "InterruptedError",
        libc::EACCES | libc::EPERM => "PermissionError",
        libc::ESRCH => "ProcessLookupError",
        libc::ETIMEDOUT => "TimeoutError",
        _ => "OSError",
    }
}

/// `os.strerror(n)`.
pub fn strerror(n: i32) -> String {
    // SAFETY: strerror 는 정적 글자를 돌려준다. 바로 복사한다
    unsafe { std::ffi::CStr::from_ptr(libc::strerror(n)).to_string_lossy().into_owned() }
}

impl PyErr {
    /// `isinstance(e, OSError)`.
    pub fn is_os(&self) -> bool {
        self.name == "OSError"
            || self.name.ends_with("Error")
                && [
                    "BlockingIOError",
                    "ChildProcessError",
                    "BrokenPipeError",
                    "ConnectionAbortedError",
                    "ConnectionRefusedError",
                    "ConnectionResetError",
                    "FileExistsError",
                    "FileNotFoundError",
                    "IsADirectoryError",
                    "NotADirectoryError",
                    "InterruptedError",
                    "PermissionError",
                    "ProcessLookupError",
                    "TimeoutError",
                ]
                .contains(&self.name.as_str())
    }

    pub fn new(name: &str, text: impl Into<String>) -> PyErr {
        PyErr { name: name.to_owned(), text: text.into() }
    }

    /// 경로 하나 든 `OSError`. `[Errno 2] No such file or directory: '/x'`.
    pub fn os(e: &io::Error, path: &Path) -> PyErr {
        PyErr::os_paths(e, Some(path), None)
    }

    /// `os.rename` 처럼 경로 둘. `[Errno 2] ...: 'a' -> 'b'`.
    pub fn os2(e: &io::Error, a: &Path, b: &Path) -> PyErr {
        PyErr::os_paths(e, Some(a), Some(b))
    }

    pub fn os_paths(e: &io::Error, a: Option<&Path>, b: Option<&Path>) -> PyErr {
        let Some(n) = e.raw_os_error() else { return PyErr::new("OSError", e.to_string()) };
        let mut text = format!("[Errno {n}] {}", strerror(n));
        if let Some(a) = a {
            text += &format!(": {}", repr_path(a));
            if let Some(b) = b {
                text += &format!(" -> {}", repr_path(b));
            }
        }
        PyErr::new(os_name(n), text)
    }
}

/// `pathlib.Path(p)` 의 글자. 겹 `/`, `.` 마디, 끝 `/` 를 지운다.
pub fn pure_path(p: &str) -> String {
    if p.is_empty() {
        return ".".to_owned();
    }
    let root = if p.starts_with("//") && !p.starts_with("///") {
        "//"
    } else if p.starts_with('/') {
        "/"
    } else {
        ""
    };
    let parts: Vec<&str> = p.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
    match (root, parts.is_empty()) {
        ("", true) => ".".to_owned(),
        (r, _) => format!("{r}{}", parts.join("/")),
    }
}

/// `common.load_config(path).raw`. 실패 글은 예외 글이다.
pub fn load_config(path: &str) -> Result<toml::Table, PyErr> {
    let p = pure_path(&crate::expand(path).to_string_lossy());
    let bytes = std::fs::read(&p).map_err(|e| PyErr::os(&e, Path::new(&p)))?;
    let text = String::from_utf8(bytes).map_err(|e| {
        let at = e.utf8_error().valid_up_to();
        let byte = e.as_bytes().get(at).copied().unwrap_or(0);
        let why = match e.utf8_error().error_len() {
            None => "unexpected end of data",
            Some(_) if (0x80..0xC2).contains(&byte) || byte > 0xF4 => "invalid start byte",
            Some(_) => "invalid continuation byte",
        };
        PyErr::new("UnicodeDecodeError", format!("'utf-8' codec can't decode byte 0x{byte:02x} in position {at}: {why}"))
    })?;
    // 글은 tomllib 과 다르다. 한 줄로 까닭과 자리만 싣는다
    let raw: toml::Table = text.parse().map_err(|e: toml::de::Error| {
        let at = e.span().map_or(0, |s| s.start).min(text.len());
        let head = text.get(..at).unwrap_or("");
        let line = head.matches('\n').count() + 1;
        let col = head.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        PyErr::new("TOMLDecodeError", format!("{} (at line {line}, column {col})", py::strip(e.message())))
    })?;
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_errors_like_python() {
        let e = io::Error::from_raw_os_error(libc::ENOENT);
        assert_eq!(PyErr::os(&e, Path::new("/x/y")).to_string(), "FileNotFoundError: [Errno 2] No such file or directory: '/x/y'");
        assert_eq!(
            PyErr::os2(&e, Path::new("a"), Path::new("b'")).to_string(),
            "FileNotFoundError: [Errno 2] No such file or directory: 'a' -> \"b'\""
        );
    }
}
