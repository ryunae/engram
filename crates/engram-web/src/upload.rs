//! 화면 양식으로 올린 파일 하나 읽기(`multipart/form-data`, RFC 7578). 새 크레이트 없이 쓰는 작은 읽개다.
//! 회계 영수증 붙이기가 처음 쓴다(2026-12-28). 칸 이름이 같은 파일 칸 하나와 글 칸(숨은 칸) 몇 개만 받는다.
//! 경계(boundary)는 머리글에서 읽고, 본문 크기 한도는 부르는 쪽이 본문을 읽을 때 건다.

/// 올린 파일과 함께 온 글 칸.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Upload {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
    pub fields: Vec<(String, String)>,
}

/// 거절 까닭 코드(`bad_form`: 꼴이 틀림, `no_file`: 파일 칸이 비었음).
pub type Fail = &'static str;

/// `Content-Type: multipart/form-data; boundary=...` 의 경계. 1~70자, 따옴표는 벗긴다.
pub fn boundary(content_type: &str) -> Option<String> {
    let mut parts = content_type.split(';');
    if !parts.next()?.trim().eq_ignore_ascii_case("multipart/form-data") {
        return None;
    }
    let b = parts.find_map(|p| {
        let (k, v) = p.split_once('=')?;
        k.trim().eq_ignore_ascii_case("boundary").then(|| v.trim().trim_matches('"').to_owned())
    })?;
    (!b.is_empty() && b.len() <= 70 && b.bytes().all(|c| c.is_ascii_graphic() || c == b' ')).then_some(b)
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| hay[i..i + needle.len()] == *needle)
}

/// `name="..."` 꼴의 값. 브라우저는 `"` 와 줄바꿈을 `%22`, `%0D`, `%0A` 로 적는다.
fn param(disposition: &str, key: &str) -> Option<String> {
    let mut rest = disposition;
    while let Some(at) = rest.find(key) {
        let before = rest[..at].chars().last();
        let after = &rest[at + key.len()..];
        if matches!(before, None | Some(' ' | ';' | '\t'))
            && let Some(v) = after.strip_prefix("=\"")
        {
            let end = v.find('"')?;
            return Some(v[..end].replace("%22", "\"").replace("%0D", "\r").replace("%0A", "\n"));
        }
        rest = after;
    }
    None
}

/// 본문에서 파일 칸(`file_field`) 하나와 글 칸들을 읽는다. 파일 칸이 둘 이상이면 첫 것만 쓴다.
pub fn parse(body: &[u8], boundary: &str, file_field: &str) -> Result<Upload, Fail> {
    let open = format!("--{boundary}");
    let delim = format!("\r\n--{boundary}");
    let mut at = find(body, open.as_bytes(), 0).ok_or("bad_form")? + open.len();
    let mut out = Upload::default();
    let mut got_file = false;
    loop {
        // 경계 뒤가 `--` 면 끝, 아니면 줄바꿈 뒤에 머리글
        let rest = &body[at..];
        if rest.starts_with(b"--") {
            break;
        }
        let rest = rest.strip_prefix(b"\r\n").ok_or("bad_form")?;
        let start = body.len() - rest.len();
        let head_end = find(body, b"\r\n\r\n", start).ok_or("bad_form")?;
        let head = std::str::from_utf8(&body[start..head_end]).map_err(|_| "bad_form")?;
        let data_start = head_end + 4;
        let data_end = find(body, delim.as_bytes(), data_start).ok_or("bad_form")?;
        let (mut disposition, mut ctype) = ("", "");
        for line in head.split("\r\n") {
            let (k, v) = line.split_once(':').ok_or("bad_form")?;
            if k.trim().eq_ignore_ascii_case("content-disposition") {
                disposition = v.trim();
            } else if k.trim().eq_ignore_ascii_case("content-type") {
                ctype = v.trim();
            }
        }
        if !disposition.to_ascii_lowercase().starts_with("form-data") {
            return Err("bad_form");
        }
        let name = param(disposition, "name").ok_or("bad_form")?;
        let data = &body[data_start..data_end];
        match param(disposition, "filename") {
            Some(file) if name == file_field && !got_file => {
                got_file = true;
                out.name = file;
                out.mime = ctype.to_ascii_lowercase();
                out.bytes = data.to_vec();
            }
            Some(_) => {}
            None => out.fields.push((name, String::from_utf8(data.to_vec()).map_err(|_| "bad_form")?)),
        }
        at = data_end + delim.len();
    }
    if !got_file || out.bytes.is_empty() || out.name.trim().is_empty() {
        return Err("no_file");
    }
    Ok(out)
}

/// 올린 파일 이름 길이 한도(API `/file` 과 같다).
pub const NAME_MAX: usize = 200;
/// 파일 하나 한도(API `/file`, `/ledger/receipt` 와 같다).
pub const FILE_MAX: usize = 10 * 1024 * 1024;
/// 그림 하나 한도(API `/image` 와 같다). 넘는 그림은 파일로 붙는다.
pub const IMAGE_MAX: usize = 2 * 1024 * 1024;
/// 올리는 양식 본문 한도(파일에 경계와 칸 몇 개만큼 여유).
pub const UPLOAD_MAX: usize = FILE_MAX + 64 * 1024;
/// 파일 종류 글 한도.
pub const MIME_MAX: usize = 100;

/// 바이트를 API 가 받는 소문자 16진 글자로.
pub fn hex(bytes: &[u8]) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(D[usize::from(b >> 4)] as char);
        out.push(D[usize::from(b & 15)] as char);
    }
    out
}

/// 올린 파일 이름: 경로가 붙어 오면 끝만, 제어 글자는 빼고 200자까지.
pub fn file_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("").trim();
    last.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (칸 이름, 파일이면 (파일 이름, 형식), 값)
    type Part<'a> = (&'a str, Option<(&'a str, &'a str)>, &'a [u8]);

    fn body(b: &str, parts: &[Part]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, file, data) in parts {
            out.extend_from_slice(format!("--{b}\r\n").as_bytes());
            match file {
                Some((f, t)) => out.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{f}\"\r\nContent-Type: {t}\r\n\r\n").as_bytes(),
                ),
                None => out.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes()),
            }
            out.extend_from_slice(data);
            out.extend_from_slice(b"\r\n");
        }
        out.extend_from_slice(format!("--{b}--\r\n").as_bytes());
        out
    }

    #[test]
    fn boundary_comes_from_the_header() {
        assert_eq!(boundary("multipart/form-data; boundary=----x1").as_deref(), Some("----x1"));
        assert_eq!(boundary("multipart/form-data; boundary=\"a b\"").as_deref(), Some("a b"));
        assert_eq!(boundary("application/x-www-form-urlencoded"), None);
        assert_eq!(boundary("multipart/form-data"), None);
    }

    #[test]
    fn reads_one_file_and_the_text_fields() {
        let png: &[u8] = b"\x89PNG\r\n--not-the-boundary\r\n\x00\x01";
        let b = body(
            "XyZ",
            &[
                ("back", None, b"txn"),
                ("file", Some(("영수증 %22a%22.png", "image/PNG")), png),
                ("file", Some(("b.png", "image/png")), b"zz"),
            ],
        );
        let u = parse(&b, "XyZ", "file").unwrap();
        assert_eq!(u.name, "영수증 \"a\".png");
        assert_eq!(u.mime, "image/png");
        assert_eq!(u.bytes, png);
        assert_eq!(u.fields, vec![("back".to_owned(), "txn".to_owned())]);
    }

    #[test]
    fn empty_or_broken_bodies_are_refused() {
        let b = body("XyZ", &[("file", Some(("", "application/octet-stream")), b"")]);
        assert_eq!(parse(&b, "XyZ", "file"), Err("no_file"));
        assert_eq!(parse(b"nothing here", "XyZ", "file"), Err("bad_form"));
        let cut = body("XyZ", &[("file", Some(("a.pdf", "application/pdf")), b"%PDF")]);
        assert_eq!(parse(&cut[..cut.len() - 12], "XyZ", "file"), Err("bad_form"));
        assert_eq!(parse(&body("XyZ", &[("note", None, b"x")]), "XyZ", "file"), Err("no_file"));
    }
}
