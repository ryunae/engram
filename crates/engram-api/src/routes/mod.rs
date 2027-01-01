//! 경로표. `make_handler` 의 `READS`, `POSTS`, `PUTS` 자리다.
//! 코어 경로는 여기, 모듈 경로는 모듈마다 한 파일(`routes/<모듈>.rs`)에 둔다. 경로를 가진 모듈은
//! `engram_core::module::api_owner` 가 정하고, 이 파일은 모듈 이름을 [`MODULES`] 표에서만 안다.

#[cfg(feature = "agent")]
mod agent;
#[cfg(feature = "ledger")]
mod ledger;
#[cfg(feature = "libretto")]
mod libretto;
#[cfg(feature = "manuscript")]
mod manuscript;
#[cfg(feature = "pm")]
mod pm;
#[cfg(feature = "rondo")]
mod rondo;
#[cfg(feature = "work")]
mod work;

use std::sync::Arc;

use crate::App;
use crate::fail::Q;
use crate::http::{Done, Job, Write};

pub(super) const OK: Done = Done::Code(200);

pub(super) fn route(write: Write, done: Done) -> Option<(Write, Done)> {
    Some((write, done))
}

type Posts = fn(&str) -> Option<(Write, Done)>;
type Reads = for<'a> fn(&'a Arc<App>, &str, &'a Q) -> Option<Job<'a>>;

/// 모듈 이름과 그 경로표. `engram_core::module::ALL` 과 같은 이름이어야 한다(시험이 본다).
/// 빌드에서 뺀 모듈(cargo feature)은 이 표에도 없다.
pub const MODULES: &[(&str, Posts, Reads)] = &[
    #[cfg(feature = "manuscript")]
    ("manuscript", manuscript::posts, manuscript::reads),
    #[cfg(feature = "work")]
    ("work", work::posts, work::reads),
    #[cfg(feature = "agent")]
    ("agent", agent::posts, agent::reads),
    #[cfg(feature = "ledger")]
    ("ledger", ledger::posts, ledger::reads),
    #[cfg(feature = "rondo")]
    ("rondo", rondo::posts, rondo::reads),
    #[cfg(feature = "libretto")]
    ("libretto", libretto::posts, libretto::reads),
    #[cfg(feature = "pm")]
    ("pm", pm::posts, pm::reads),
];

/// 이 실행 파일에 빌드된 모듈 이름.
pub fn built() -> Vec<&'static str> {
    MODULES.iter().map(|m| m.0).collect()
}

fn module_of(path: &str) -> Option<&'static (&'static str, Posts, Reads)> {
    let owner = engram_core::module::api_owner(path)?;
    MODULES.iter().find(|m| m.0 == owner.name())
}

pub fn posts(path: &str) -> Option<(Write, Done)> {
    if let Some(m) = module_of(path) {
        return (m.1)(path);
    }
    match path {
        "/capture" => route(|a, d| Box::pin(a.capture(d)), Done::Made),
        "/remember" => route(|a, d| Box::pin(a.remember(d)), Done::Made),
        "/project" => route(|a, d| Box::pin(a.create_project(d)), Done::Made),
        "/daily" => route(|a, d| Box::pin(a.daily(d)), Done::Created),
        "/meal" => route(|a, d| Box::pin(a.meal(d)), OK),
        "/routine" => route(|a, d| Box::pin(a.routine(d)), OK),
        "/alias" => route(|a, d| Box::pin(a.add_alias(d)), OK),
        "/alias/remove" => route(|a, d| Box::pin(a.remove_alias(d)), OK),
        "/tags" => route(|a, d| Box::pin(a.tag_op(d)), OK),
        "/tags/undo" => route(|a, d| Box::pin(a.tag_undo(d)), OK),
        "/prefs" => route(|a, d| Box::pin(a.pref_set(d)), OK),
        "/recent" => route(|a, d| Box::pin(a.recent_push(d)), OK),
        "/type/view" => route(|a, d| Box::pin(a.type_view(d)), OK),
        "/type/body" => route(|a, d| Box::pin(a.type_body(d)), OK),
        "/image" => route(|a, d| Box::pin(a.image_add(d)), OK),
        "/image/sweep" => route(|a, d| Box::pin(a.image_sweep(d)), OK),
        "/file" => route(|a, d| Box::pin(a.file_add(d)), OK),
        "/file/sweep" => route(|a, d| Box::pin(a.file_sweep(d)), OK),
        "/link" => route(|a, d| Box::pin(a.add_link(d)), OK),
        "/link/remove" => route(|a, d| Box::pin(a.remove_link(d)), OK),
        "/parent" => route(|a, d| Box::pin(a.set_parent(d)), OK),
        "/board/spots" => route(|a, d| Box::pin(a.set_spots(d)), OK),
        "/board/spots/patch" => route(|a, d| Box::pin(a.patch_spots(d)), OK),
        "/purge" => route(|a, d| Box::pin(a.purge(d)), OK),
        "/purge-item" => route(|a, d| Box::pin(a.purge_item(d)), OK),
        "/clear-history" => route(|a, d| Box::pin(a.clear_history(d)), OK),
        "/purge-switch" => route(|a, d| Box::pin(a.purge_switch(d)), OK),
        "/share" => route(|a, d| Box::pin(a.share_new(d)), Done::Code(201)),
        "/share/refresh" => route(|a, d| Box::pin(a.share_refresh(d)), OK),
        "/share/auto" => route(|a, d| Box::pin(a.share_auto(d)), OK),
        "/share/revoke" => route(|a, d| Box::pin(a.share_revoke(d)), OK),
        "/share/form" => route(|a, d| Box::pin(a.share_form_new(d)), Done::Code(201)),
        "/share/accept" => route(|a, d| Box::pin(a.share_accept(d)), OK),
        "/share/discard" => route(|a, d| Box::pin(a.share_discard(d)), OK),
        "/share/close" => route(|a, d| Box::pin(a.share_close(d)), OK),
        "/share/comments" => route(|a, d| Box::pin(a.share_comments(d)), OK),
        "/proposals" => route(|a, d| Box::pin(a.propose(d)), Done::Made),
        "/proposals/accept" => route(|a, d| Box::pin(a.proposal_accept(d)), OK),
        "/proposals/reject" => route(|a, d| Box::pin(a.proposal_reject(d)), OK),
        "/proposals/later" => route(|a, d| Box::pin(a.proposal_later(d)), OK),
        "/sets/revert" => route(|a, d| Box::pin(a.set_revert(d)), OK),
        "/sets/note" => route(|a, d| Box::pin(a.set_note(d)), OK),
        "/stars/split" => route(|a, d| Box::pin(a.star_split(d)), OK),
        "/stars/skip" => route(|a, d| Box::pin(a.star_skip(d)), OK),
        "/stars/fix" => route(|a, d| Box::pin(a.star_fix(d)), OK),
        "/stars/rename" => route(|a, d| Box::pin(a.star_rename(d)), OK),
        "/stars/merge" => route(|a, d| Box::pin(a.star_merge(d)), OK),
        _ => None,
    }
}

pub fn puts(path: &str) -> Option<(Write, Done)> {
    match path {
        "/item" => route(|a, d| Box::pin(a.update_item(d)), OK),
        "/type" => route(|a, d| Box::pin(a.put_type(d)), OK),
        _ => None,
    }
}

pub fn reads<'a>(a: &'a Arc<App>, path: &str, q: &'a Q) -> Option<Job<'a>> {
    if let Some(m) = module_of(path) {
        return (m.2)(a, path, q);
    }
    Some(match path {
        // `/find` 는 로그 줄에 걸린 시간을 적느라 `http.rs` 가 바로 부른다
        "/item" => Box::pin(a.item(q)),
        "/item/versions" => Box::pin(a.item_versions(q)),
        "/item/version" => Box::pin(a.item_version(q)),
        "/item/version/compare" => Box::pin(a.item_version_compare(q)),
        "/items" => Box::pin(a.items(q)),
        "/today" => Box::pin(a.today(q)),
        "/day" => Box::pin(a.day(q)),
        "/period" => Box::pin(a.period(q)),
        "/agenda" => Box::pin(a.agenda(q, false)),
        "/todos" => Box::pin(a.todos(q, false)),
        "/projects" => Box::pin(a.projects(q)),
        "/project" => Box::pin(a.project(q)),
        "/days" => Box::pin(a.days(q)),
        "/triage" => Box::pin(a.triage(q)),
        "/memories" => Box::pin(a.memories(q)),
        "/resolve" => Box::pin(a.resolve(q)),
        "/links" => Box::pin(a.links(q)),
        "/names" => Box::pin(a.names(q)),
        "/unlinked" => Box::pin(a.unlinked(q)),
        "/dangling" => Box::pin(a.dangling(q)),
        "/section_refs" => Box::pin(a.section_refs()),
        "/highlights" => Box::pin(a.highlights(q)),
        "/journal" => Box::pin(a.journal(q)),
        "/changes" => Box::pin(a.changes(q)),
        "/activity" => Box::pin(a.activity(q)),
        "/trend" => Box::pin(a.trend(q)),
        "/progress" => Box::pin(a.progress(q)),
        "/types" => Box::pin(a.types(q)),
        "/type/items" => Box::pin(a.type_items(q)),
        "/daily" => Box::pin(a.daily_read(q)),
        "/routines" => Box::pin(a.routines(q)),
        "/drift" => Box::pin(a.drift(q)),
        "/board" => Box::pin(a.board(q)),
        "/tags" => Box::pin(a.tags(q)),
        "/note_tree" => Box::pin(a.note_tree(q)),
        "/prefs" => Box::pin(a.prefs(q)),
        "/recent" => Box::pin(a.recent(q)),
        "/image" => Box::pin(a.image(q)),
        "/file" => Box::pin(a.file(q)),
        "/rejects" => Box::pin(a.rejects(q)),
        "/timings" => Box::pin(a.find_times(q)),
        "/brief/reads" => Box::pin(a.brief_reads(q)),
        "/band" => Box::pin(a.band(q)),
        "/shares" => Box::pin(a.shares(q)),
        "/shares/rows" => Box::pin(a.share_rows(q)),
        "/proposals" => Box::pin(a.proposals(q)),
        "/proposal" => Box::pin(a.proposal(q)),
        "/sets" => Box::pin(a.sets(q)),
        "/set" => Box::pin(a.set(q)),
        "/stars" => Box::pin(a.stars(q)),
        "/star" => Box::pin(a.star(q)),
        "/stars/merge" => Box::pin(a.star_merge_plan(q)),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(
        feature = "manuscript",
        feature = "work",
        feature = "agent",
        feature = "ledger",
        feature = "rondo",
        feature = "libretto",
        feature = "pm"
    ))]
    #[test]
    fn module_table_matches_core() {
        let mut ours: Vec<&str> = MODULES.iter().map(|m| m.0).collect();
        let mut core: Vec<&str> = engram_core::module::ALL.iter().map(|m| m.name()).collect();
        ours.sort();
        core.sort();
        assert_eq!(ours, core, "routes::MODULES 와 module::ALL 이 같아야 한다");
    }

    #[cfg(all(
        feature = "manuscript",
        feature = "work",
        feature = "agent",
        feature = "ledger",
        feature = "rondo",
        feature = "libretto",
        feature = "pm"
    ))]
    #[test]
    fn module_posts_stay_out_of_core() {
        // 모듈 경로가 코어 표에도 있으면 어느 쪽이 받는지 헷갈린다
        for p in
            ["/ms/proposal", "/ms/findings", "/work/post", "/agent/assign", "/ledger/post", "/rondo/switch", "/libretto/send", "/pm/record"]
        {
            assert!(module_of(p).is_some(), "{p}");
        }
        assert!(module_of("/capture").is_none());
    }
}
