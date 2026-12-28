//! 리베레토 연결(`/libretto`)의 경로표. 모두 주인만이다(모듈의 범위가 owner). 처리는 `crate::libretto`.

use std::sync::Arc;

use super::{OK, route};
use crate::App;
use crate::fail::Q;
use crate::http::{Done, Job, Write};

pub fn posts(path: &str) -> Option<(Write, Done)> {
    match path {
        "/libretto/switch" => route(|a, d| Box::pin(a.libretto_switch(d)), OK),
        "/libretto/send" => route(|a, d| Box::pin(a.libretto_send(d)), OK),
        "/libretto/again" => route(|a, d| Box::pin(a.libretto_again(d)), OK),
        "/libretto/cancel" => route(|a, d| Box::pin(a.libretto_cancel(d)), OK),
        // 고친 노트를 이번에는 보내지 않음(또 고칠 때까지 묻지 않음)
        "/libretto/skip" => route(|a, d| Box::pin(a.libretto_skip(d)), OK),
        _ => None,
    }
}

pub fn reads<'a>(a: &'a Arc<App>, path: &str, q: &'a Q) -> Option<Job<'a>> {
    Some(match path {
        "/libretto" => Box::pin(a.libretto_state()),
        // 나갈 글 그대로와 막는 까닭(확인 화면)
        "/libretto/preview" => Box::pin(a.libretto_preview(q)),
        "/libretto/sends" => Box::pin(a.libretto_sends(q)),
        "/libretto/send" => Box::pin(a.libretto_send_one(q)),
        // 받은 뒤에 고친 노트(나갈 글이 정말 달라졌는지 changed)
        "/libretto/resends" => Box::pin(a.libretto_resends(q)),
        // 리베레토에서 읽어 온 글 목록. fresh=1 이면 먼저 물어 본다(화면을 열 때, 1분에 한 번까지)
        "/libretto/posts" => Box::pin(a.libretto_posts(q)),
        _ => return None,
    })
}
