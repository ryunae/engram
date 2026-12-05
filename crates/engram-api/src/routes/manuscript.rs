//! 모듈 원고(`/ms`)의 경로표. 켜졌는지와 토큰 범위는 `routes` 와 `token` 이 모듈 목록으로 본다.

use std::sync::Arc;

use super::{OK, route};
use crate::App;
use crate::fail::Q;
use crate::http::{Done, Job, Write};

pub fn posts(path: &str) -> Option<(Write, Done)> {
    match path {
        "/ms/init" => route(|a, d| Box::pin(a.ms_init(d)), OK),
        "/ms/add" => route(|a, d| Box::pin(a.ms_add(d)), Done::Made),
        "/ms/move" => route(|a, d| Box::pin(a.ms_move(d)), OK),
        "/ms/renumber" => route(|a, d| Box::pin(a.ms_renumber(d)), OK),
        "/ms/snapshot" => route(|a, d| Box::pin(a.ms_snap(d)), OK),
        "/ms/snapshot/rename" => route(|a, d| Box::pin(a.ms_snap_rename(d)), OK),
        "/ms/snapshot/restore" => route(|a, d| Box::pin(a.ms_restore(d)), OK),
        "/ms/proposal" => route(|a, d| Box::pin(a.ms_propose(d)), OK),
        "/ms/proposal/accept" => route(|a, d| Box::pin(a.ms_accept(d)), OK),
        "/ms/proposal/reject" => route(|a, d| Box::pin(a.ms_reject(d)), OK),
        "/ms/findings" => route(|a, d| Box::pin(a.ms_find_add(d)), OK),
        "/ms/finding/set" => route(|a, d| Box::pin(a.ms_finding_set(d)), OK),
        "/ms/check" => route(|a, d| Box::pin(a.ms_check(d)), OK),
        "/ms/spots" => route(|a, d| Box::pin(a.ms_put_spots(d)), OK),
        "/ms/shelve" => route(|a, d| Box::pin(a.ms_shelve(d)), OK),
        "/ms/purge" => route(|a, d| Box::pin(a.ms_purge(d)), OK),
        "/ms/purge-trash" => route(|a, d| Box::pin(a.ms_purge_trash(d)), OK),
        "/ms/replace" => route(|a, d| Box::pin(a.ms_replace(d)), OK),
        "/ms/replace/undo" => route(|a, d| Box::pin(a.ms_replace_undo(d)), OK),
        _ => None,
    }
}

pub fn reads<'a>(a: &'a Arc<App>, path: &str, q: &'a Q) -> Option<Job<'a>> {
    Some(match path {
        "/ms/children" => Box::pin(a.ms_children(q)),
        "/ms/scene" => Box::pin(a.ms_scene(q)),
        "/ms/words" => Box::pin(a.ms_words(q)),
        "/ms/tree" => Box::pin(a.ms_tree(q)),
        "/ms/books" => Box::pin(a.ms_books(q)),
        "/ms/daily" => Box::pin(a.ms_daily(q)),
        "/ms/library" => Box::pin(a.ms_library(q)),
        "/ms/find" => Box::pin(a.ms_find(q)),
        "/ms/find-exact" => Box::pin(a.ms_find_exact(q)),
        "/ms/context" => Box::pin(a.ms_context(q)),
        "/ms/snapshots" => Box::pin(a.ms_snapshots(q)),
        "/ms/snapshot" => Box::pin(a.ms_snapshot(q)),
        "/ms/snapshot/compare" => Box::pin(a.ms_compare(q)),
        "/ms/proposals" => Box::pin(a.ms_proposals(q)),
        "/ms/proposal" => Box::pin(a.ms_proposal(q)),
        "/ms/findings" => Box::pin(a.ms_findings(q)),
        "/ms/spots" => Box::pin(a.ms_spots(q)),
        _ => return None,
    })
}
