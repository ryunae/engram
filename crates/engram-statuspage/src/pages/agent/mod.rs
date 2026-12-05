//! 모듈 AI 담당(`agent`)의 화면 그리기: `/ai` 화면(`ai.rs`)과 대시보드의 「AI 리포트」 카드(`report.rs`). 길은 `screen/agent.rs`.
//! 이 모듈의 CSS 는 `assets/agent/` 에 있다.

use super::*;

mod ai;
mod report;

pub use ai::*;
pub use report::*;
