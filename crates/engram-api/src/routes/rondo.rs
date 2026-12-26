//! 론도 연결(`/rondo`)의 경로표. 스위치 읽기와 바꾸기뿐이다. 론도 토큰이 읽는 `/brief`·`/memories` 는 코어 경로이고
//! 연결이 열렸는지는 `http::serve` 가 본다.

use std::sync::Arc;

use super::{OK, route};
use crate::App;
use crate::fail::Q;
use crate::http::{Done, Job, Write};

pub fn posts(path: &str) -> Option<(Write, Done)> {
    match path {
        "/rondo/switch" => route(|a, d| Box::pin(a.door_switch("rondo", d)), OK),
        _ => None,
    }
}

pub fn reads<'a>(a: &'a Arc<App>, path: &str, _q: &'a Q) -> Option<Job<'a>> {
    Some(match path {
        "/rondo" => Box::pin(a.door_state("rondo")),
        _ => return None,
    })
}
