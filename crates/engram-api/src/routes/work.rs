//! 모듈 작업판(`/work`)의 경로표. 켜졌는지와 토큰 범위는 `routes` 와 `token` 이 모듈 목록으로 본다.

use std::sync::Arc;

use super::{OK, route};
use crate::App;
use crate::fail::Q;
use crate::http::{Done, Job, Write};

pub fn posts(path: &str) -> Option<(Write, Done)> {
    match path {
        "/work/add" => route(|a, d| Box::pin(a.work_add(d)), Done::Made),
        "/work/touch" => route(|a, d| Box::pin(a.work_touch(d)), OK),
        "/work/claim" => route(|a, d| Box::pin(a.work_write("claim", d)), OK),
        "/work/post" => route(|a, d| Box::pin(a.work_write("post", d)), OK),
        "/work/done" => route(|a, d| Box::pin(a.work_write("done", d)), OK),
        "/work/release" => route(|a, d| Box::pin(a.work_write("release", d)), OK),
        "/work/report" => route(|a, d| Box::pin(a.work_write("report", d)), OK),
        _ => None,
    }
}

pub fn reads<'a>(a: &'a Arc<App>, path: &str, q: &'a Q) -> Option<Job<'a>> {
    Some(match path {
        "/work" => Box::pin(a.work(q)),
        "/work/start" => Box::pin(a.work_start(q)),
        "/work/now" => Box::pin(a.work_now(q)),
        "/work/overview" => Box::pin(a.work_overview(q)),
        "/work/board" => Box::pin(a.work_board(q)),
        "/work/unsaid" => Box::pin(a.work_unsaid(q)),
        _ => return None,
    })
}
