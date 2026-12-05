//! 닫힌 `.scriv` 가져오기와 공식 앱으로 내보내기(SPEC 3.7). `.scriv` 형식을 아는 코드는 이 모듈에만 있다.
//!
//! - `rtf`: RTF ↔ 마크다운
//! - `pack`: 패키지 읽기(잠금 검사)와 쓰기
//! - `plan`: 읽은 패키지 → Engram 에 만들 글 목록(아무것도 부르지 않는다)
//! - `engram`: 코어 HTTP API 로 미리 보기·적용·내보낼 글 읽기

pub mod engram;
pub mod pack;
pub mod plan;
pub mod rtf;
