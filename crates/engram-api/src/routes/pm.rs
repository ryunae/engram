//! PM 연결(`/pm`)의 경로표. 프로젝트 목록, 하나, 기간 읽기와 확정한 점검과 결정 남기기는 PM 토큰(범위 pm)과 주인이 쓴다. 스위치
//! 읽기와 바꾸기, 확정할 점검 수는 주인만이다. 연결이 열렸는지는 `http::serve` 가 본다(`token::pm_needs_door`).

use std::sync::Arc;

use super::{OK, route};
use crate::App;
use crate::fail::Q;
use crate::http::{Done, Job, Write};

pub fn posts(path: &str) -> Option<(Write, Done)> {
    match path {
        "/pm/record" => route(|a, d| Box::pin(a.pm_record(d)), Done::Made),
        "/pm/switch" => route(|a, d| Box::pin(a.door_switch("pm", d)), OK),
        _ => None,
    }
}

pub fn reads<'a>(a: &'a Arc<App>, path: &str, q: &'a Q) -> Option<Job<'a>> {
    Some(match path {
        "/pm" => Box::pin(a.door_state("pm")),
        "/pm/waiting" => Box::pin(a.pm_waiting()),
        "/pm/projects" => Box::pin(a.pm_projects()),
        "/pm/project" => Box::pin(a.pm_project(q)),
        "/pm/timeline" => Box::pin(a.pm_timeline(q)),
        _ => return None,
    })
}
