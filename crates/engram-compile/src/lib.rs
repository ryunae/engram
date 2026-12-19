//! 원고 묶기(컴파일). 바인더 차례로 받은 글을 파일 하나로 낸다: `txt`, `docx`(워드), `hwpx`(한글), `pdf`, `epub`(전자책).
//!
//! 부르는 쪽이 넣을 글만 차례대로 준다(제외·취소한 글과 시트는 주지 않는다). 여기서는 글을 읽어 오지 않는다.
//! 본문은 마크다운이고, 옮기는 서식은 굵게·기울임·제목 줄(`#`)·장면 나눔 줄(`---`, `***`)뿐이다. 나머지 표시는 글자 그대로 둔다.
//! 각주(`[^1]` 과 `[^1]: 글`)는 docx·hwpx·epub 에서 각주가 되고 pdf 에서는 장 끝 미주가 된다. txt 는 원문 그대로다.
//!
//! - `text`: 본문을 덩이(`Block`)로
//! - `txt`, `docx`, `hwpx`, `pdf`, `epub`: 덩이를 파일로
//! - `pack`: zip 과 XML 글자

mod docx;
mod epub;
mod hwpx;
mod pack;
mod pdf;
mod text;
mod txt;

pub use text::{Block, Run};

/// 글 하나. `heading` 이 있으면 그 줄이 제목으로 나간다(장·회차). 없으면 본문만 나가고, 앞의 글과는 빈 줄로 나뉜다(장면).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub heading: Option<String>,
    /// 원고 바로 아래가 1.
    pub depth: usize,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    /// 맨 앞에 크게 나가는 이름. 비면 내지 않는다.
    pub title: String,
    pub parts: Vec<Part>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Txt,
    Docx,
    Hwpx,
    Pdf,
    Epub,
}

impl Format {
    pub const ALL: [Format; 5] = [Format::Txt, Format::Docx, Format::Hwpx, Format::Pdf, Format::Epub];

    /// 파일 이름 끝이자 고르는 이름.
    pub fn ext(self) -> &'static str {
        match self {
            Format::Txt => "txt",
            Format::Docx => "docx",
            Format::Hwpx => "hwpx",
            Format::Pdf => "pdf",
            Format::Epub => "epub",
        }
    }

    pub fn named(name: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|f| f.ext() == name)
    }

    pub fn media_type(self) -> &'static str {
        match self {
            Format::Txt => "text/plain; charset=utf-8",
            Format::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Format::Hwpx => "application/hwp+zip",
            Format::Pdf => "application/pdf",
            Format::Epub => "application/epub+zip",
        }
    }
}

/// 원고를 파일 하나로. 실패는 사람이 읽는 한 줄이다.
pub fn compile(book: &Book, format: Format) -> Result<Vec<u8>, String> {
    let blocks = text::blocks(book, format != Format::Txt);
    match format {
        Format::Txt => Ok(txt::write(&blocks)),
        Format::Docx => docx::write(&book.title, &blocks),
        Format::Hwpx => hwpx::write(&book.title, &blocks),
        Format::Pdf => pdf::write(&book.title, &blocks),
        Format::Epub => epub::write(&book.title, &blocks),
    }
}
