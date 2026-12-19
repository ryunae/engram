//! docx·hwpx·epub 이 같이 쓰는 것: zip 묶기와 XML 글자.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// (이름, 내용, 눌러 담는가) 차례대로 zip 하나로. 시각은 늘 같은 값이라 같은 글이면 같은 파일이 나온다.
pub fn zip(files: &[(&str, &[u8], bool)]) -> Result<Vec<u8>, String> {
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data, deflate) in files {
        let how = if *deflate { CompressionMethod::Deflated } else { CompressionMethod::Stored };
        let opts = SimpleFileOptions::default().compression_method(how).last_modified_time(zip::DateTime::default());
        z.start_file(*name, opts)
            .and_then(|()| z.write_all(data).map_err(Into::into))
            .map_err(|e| format!("zip 으로 묶지 못했어요: {e}"))?;
    }
    z.finish().map(Cursor::into_inner).map_err(|e| format!("zip 으로 묶지 못했어요: {e}"))
}

/// XML 글자와 속성 값. XML 1.0 이 받지 않는 제어 글자는 뺀다.
pub fn x(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(' '),
            c if (c as u32) < 0x20 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => out.push(c),
        }
    }
    out
}
