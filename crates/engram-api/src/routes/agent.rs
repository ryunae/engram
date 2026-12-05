//! 모듈 AI 담당(`/agent`)의 경로표. 켜졌는지와 토큰 범위는 `routes` 와 `token` 이 모듈 목록으로 본다.

use std::sync::Arc;

use super::{OK, route};
use crate::App;
use crate::fail::Q;
use crate::http::{Done, Job, Write};

pub fn posts(path: &str) -> Option<(Write, Done)> {
    match path {
        "/agent/assign" => route(|a, d| Box::pin(a.agent_assign_set(d)), OK),
        "/agent/report/read" => route(|a, d| Box::pin(a.agent_report_read(d)), OK),
        "/agent/job" => route(|a, d| Box::pin(a.agent_job_ask(d)), OK),
        _ => None,
    }
}

pub fn reads<'a>(a: &'a Arc<App>, path: &str, q: &'a Q) -> Option<Job<'a>> {
    Some(match path {
        "/agent/assign" => Box::pin(a.agent_assign(q)),
        "/agent/models" => Box::pin(a.agent_models(q)),
        "/agent/runs" => Box::pin(a.agent_runs(q)),
        "/agent/spend" => Box::pin(a.agent_spend(q)),
        "/agent/reports" => Box::pin(a.agent_reports(q)),
        "/agent/jobs" => Box::pin(a.agent_jobs(q)),
        _ => return None,
    })
}
