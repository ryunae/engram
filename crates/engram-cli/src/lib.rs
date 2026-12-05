//! CLI 와 화면이 함께 쓰는 것. 화면도 `cli.md`, `cli.who`, `cli.change_line`, `cli.call` 을 쓴다.

pub mod args;
pub mod commands;
pub mod http;
pub mod ids;
#[cfg(feature = "ledger")]
pub mod ledger_migrate;
#[cfg(feature = "manuscript")]
pub mod ms;
pub mod render;
pub mod repodocs;
#[cfg(feature = "work")]
pub mod work;

use engram_core::json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    Code(u16),
    Unreachable,
    Timeout,
}

impl Status {
    /// API 가 본문을 주지 못했다.
    pub fn unanswered(self) -> bool {
        !matches!(self, Status::Code(_))
    }

    pub fn text(self) -> String {
        match self {
            Status::Code(c) => c.to_string(),
            Status::Unreachable => "None".to_owned(),
            Status::Timeout => "timeout".to_owned(),
        }
    }

    pub fn exit(self) -> (i32, &'static str) {
        match self {
            Status::Code(400 | 404) => (2, if self == Status::Code(400) { "입력이 맞지 않아요" } else { "찾을 수 없어요" }),
            Status::Code(409) => (3, "충돌이라 아무것도 바꾸지 않았어요"),
            Status::Code(422) => (4, "비밀값으로 보여 남기지 않았어요"),
            Status::Unreachable => (5, "Engram API 에 닿지 않아요"),
            Status::Timeout => (6, "Engram 답이 늦어요. 남았을 수 있으니 같은 명령을 그대로 다시 보내 확인하세요"),
            Status::Code(_) => (1, "Engram API 오류예요"),
        }
    }
}

#[derive(Debug)]
pub enum Stop {
    /// 설정이나 입력을 못 읽음. `ap.error`, 종료 2
    Input(String),
    /// `SystemExit(글)`, 종료 1
    Say(String),
    /// 잡지 않은 예외로 죽는 자리, 종료 1
    Crash(String),
    Api(Status, Value),
}
