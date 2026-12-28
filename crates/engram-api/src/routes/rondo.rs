//! 론도 연결(`/rondo`)의 경로표. 스위치 읽기와 바꾸기, 론도가 읽어 갈 기억 목록(주인 화면용), 작업실에서 읽어 온 작업 목록과
//! 「할 일」에 붙는 끝난 일(`board`)이다. 모두 주인만이다. 론도 토큰이 읽는 `/brief`·`/memories` 는 코어 경로이고 연결이 열렸는지는
//! `http::serve` 가 본다.

use std::sync::Arc;

use super::{OK, route};
use crate::App;
use crate::fail::Q;
use crate::http::{Done, Job, Write};

pub fn posts(path: &str) -> Option<(Write, Done)> {
    match path {
        "/rondo/switch" => route(|a, d| Box::pin(a.rondo_switch(d)), OK),
        _ => None,
    }
}

pub fn reads<'a>(a: &'a Arc<App>, path: &str, q: &'a Q) -> Option<Job<'a>> {
    Some(match path {
        "/rondo" => Box::pin(a.door_state("rondo")),
        // 론도 토큰의 `/memories` 와 같은 목록(번호, 제목, 태그). 연결이 닫혀 있어도 주인은 무엇이 갈지 본다
        "/rondo/memories" => Box::pin(a.memories_marked()),
        // 작업실에서 마지막으로 읽은 작업 목록(「론도」 칸)과 「할 일」에 붙는 끝난 일. fresh=1 이면 먼저 물어 본다
        "/rondo/board" => Box::pin(a.rondo_board(q)),
        "/rondo/lines" => Box::pin(a.rondo_lines(q)),
        _ => return None,
    })
}
