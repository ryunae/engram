//! 모듈 원고(`manuscript`)의 화면 그리기: 원고 화면(`write.rs`), 원고 고르기·책 칸(`write_books.rs`), 「목록」 보기(`write_list.rs`).
//! 길은 `screen/manuscript.rs`, 이 모듈의 CSS·JS 는 `assets/manuscript/` 에 있다.

use super::*;

mod write;
mod write_ai;
mod write_books;
mod write_list;

pub use write::*;
pub use write_books::*;
