//! 프로젝트 화면(`/projects`, `/projects/<번호>`, 2026-12-29 옛 화면에서 옮김)의 HTML. 내용과 .md·.json 은 `views::projects`,
//! 쓰기는 `crate::project_write` 다.
//!
//! 공용 부품을 쓴다: 머리(노트 목록과 같은 `.nhd`), 칩 줄(`chip_links`), 한 줄 넣기 칸(`add_line`), 묻는 카드(`ask`), 줄(`row`),
//! 접는 묶음(`bunch`), 구역(`section`), 항목 화면 머리(`.ihd`)와 칸 줄(`.flds`), 입력 칸(`field`), 고르기 칸(`choice`, `star_choice`),
//! 글 칸(`text_area`). 프로젝트 화면의 두 줄기(`.pwrap`, 넓으면 두 칸)는 여기서 처음 만든 공용 틀이다.

use super::*;
use crate::views::projects::{EditForm, ListView, NAME_MAX, PageView, REPOS_MAX, SUMMARY_MAX};

fn rows(list: &[Row], you: &You) -> Html {
    html! { div.rows.nt { @for r in list { (row(r, you)) } } }
}

/// 목록 한 장(한 종류). 넓은 화면 프로젝트 화면의 왼쪽 칸도 같은 부품이다.
pub(crate) fn list(v: &ListView, you: &You) -> Html {
    let new = usable(v.new.as_ref(), you);
    html! {
        section.sec.nlist.plist data-role=(role::PROJECTS) data-kind=(v.sub.code()) aria-labelledby="h-projects" {
            div.nhd { h2 id="h-projects" { (words::PJ_TITLE) small { (v.live) } } }
            nav aria-label=(words::PJ_KINDS) { (chip_links(&v.chips, role::PJ_KINDS)) }
            @if let Some(a) = new { (add_line(a, None, role::PJ_NEW, v.sub.placeholder(), v.sub.placeholder())) }
            @if !v.review.is_empty() {
                div data-role=(role::PJ_REVIEW) {
                    h3 data-role=(role::GROUP) { (words::PJ_REVIEW) }
                    div.rows { @for r in &v.review { (ask(r, you)) } }
                    @if v.review_more > 0 { p.more data-role=(role::MORE) { (words::more(v.review_more)) } }
                }
            }
            div data-role=(role::PJ_GROUPS) {
                @if v.groups.is_empty() { p.empty { (v.sub.empty()) } }
                @for g in &v.groups {
                    @if let Some(l) = &g.label { h3 data-role=(role::GROUP) { (l) } }
                    (rows(&g.rows, you))
                }
            }
            @for (code, title, list, what) in [("paused", words::PJ_PAUSED, &v.paused, role::PJ_PAUSED), ("ended", words::PJ_ENDED, &v.ended, role::PJ_ENDED)] {
                @if !list.is_empty() {
                    div data-role=(what) {
                        (bunch(code, title, &list.len().to_string(), None, list.iter().any(|r| r.sel), rows(list, you)))
                    }
                }
            }
        }
    }
}

/// 글 칸(공용 부품, 본문 칸과 같은 `.fld .area`). 요약, 작업일지처럼 여러 줄 글 하나. `short` 면 짧은 칸(`.short`).
pub(crate) fn text_area(label: &str, name: &str, value: &str, lines: u8, max: usize, required: bool, short: bool) -> Html {
    html! {
        label.fld {
            span.lb { (label) }
            textarea.area.short[short] name=(name) rows=(lines) maxlength=(max) required[required] { (value) }
        }
    }
}

fn edit_form(e: &EditForm) -> Html {
    let opts = vec![crate::ledger::Choice { label: "", opts: e.statuses.iter().map(|x| (x.clone(), x.clone())).collect() }];
    html! {
        form.edit method="post" action=(e.act.path) data-role=(role::PJ_EDIT) {
            (hidden(&e.act))
            (field(words::PJ_NAME, "name", &e.name, NAME_MAX, None, true))
            (choice(words::PJ_STATUS, "status", "", &opts, &e.status, true))
            (field(words::PJ_DUE, "due", &e.due, 20, Some(words::PJ_DUE_HINT), false))
            @for s in &e.stars { (star_choice(words::PJ_STAR, "star", words::PJ_NO_STAR, &e.targets, Some(s.as_str()), None)) }
            (star_choice(if e.stars.is_empty() { words::PJ_STAR } else { words::PJ_STAR_MORE }, "star", words::PJ_NO_STAR, &e.targets, None, None))
            (field(words::PJ_REPOS, "repos", &e.repos, REPOS_MAX, Some(words::PJ_REPOS_HINT), false))
            @if let Some(x) = &e.summary { (text_area(words::PJ_SUMMARY, "summary", x, 4, SUMMARY_MAX, false, true)) }
            div.acts {
                button.b.p type="submit" data-role=(role::ACTION) data-action=(e.act.action.name) { (icon(Icon::Accept, Size::Row)) span { (words::ITEM_SAVE) } }
                a.b href=(e.cancel) { (icon(Icon::Reject, Size::Row)) span { (words::ITEM_CANCEL) } }
            }
        }
    }
}

fn log_form(a: &Act, back: &str) -> Html {
    html! {
        form.edit method="post" action=(a.path) data-role=(role::PJ_LOG) {
            (hidden(a))
            (text_area(words::PJ_LOG, "text", "", 5, crate::project_write::LOG_MAX, true, false))
            div.acts {
                button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) { (icon(Icon::Accept, Size::Row)) span { (a.label()) } }
                a.b href=(back) { (icon(Icon::Reject, Size::Row)) span { (words::PJ_CANCEL) } }
            }
        }
    }
}

/// 프로젝트 화면 하나. 머리와 정보 칸, 동작 줄(또는 연 양식), 그 아래 두 줄기(할 일 쪽 | 기록 쪽).
pub(crate) fn page(v: &PageView, you: &You) -> Html {
    let here = crate::views::projects::page_href(&v.id);
    let chips: Vec<Chip> =
        v.stars.iter().map(|(n, h)| Chip { code: "star", label: n.clone(), count: None, href: h.clone(), here: false }).collect();
    html! {
        article.item.proj data-role=(role::PROJECT) data-id=(v.id) data-kind=(Kind::Project.code()) data-version=(v.version) {
            header.ihd {
                span.ki title=(Kind::Project.word()) { (icon(Icon::Folder, Size::Row)) }
                div {
                    h1 { (v.name) }
                    @if !v.meta.is_empty() {
                        p.m { @for (i, m) in v.meta.iter().enumerate() { @if i > 0 { span.sep aria-hidden="true" { " | " } } span { (m) } } }
                    }
                    @if v.edit.is_none() { (chip_links(&chips, role::PJ_STARS)) }
                }
            }
            @if let Some(e) = &v.edit {
                (edit_form(e))
            } @else {
                @if !v.facts.is_empty() {
                    dl.flds {
                        @for (k, x, h) in &v.facts {
                            div { dt { (k) } dd { @if let Some(h) = h { a.tl href=(h) { (x) } } @else { (x) } } }
                        }
                    }
                }
                @if let Some(a) = usable(v.log.as_ref(), you) {
                    (log_form(a, &here))
                } @else {
                    div.acts data-role=(role::PJ_ACTS) {
                        @if let Some(h) = &v.edit_href {
                            a.b.p href=(h) data-role=(role::ACTION) data-action="project_set" { (icon(Icon::Edit, Size::Row)) span { (words::PJ_EDIT_OPEN) } }
                        }
                        @if let Some(h) = &v.log_href {
                            a.b href=(h) data-role=(role::ACTION) data-action="project_log" { (icon(Icon::Note, Size::Row)) span { (words::PJ_LOG_OPEN) } }
                        }
                        @if let Some(o) = &v.old { a.b href=(o) { (icon(Icon::Open, Size::Row)) span { (words::ITEM_OPEN_OLD) } } }
                    }
                }
            }
        }
        div.pwrap data-role=(role::PJ_COLS) {
            div.col {
                (section(&v.tasks, you))
                @if !v.done.is_empty() {
                    div.sec data-role=(role::PJ_DONE) {
                        (bunch("done", words::PJ_DONE_FOLD, &(v.done.len() + v.done_more).to_string(), None, false, html! {
                            (rows(&v.done, you))
                            @if v.done_more > 0 { p.more data-role=(role::MORE) { (words::more(v.done_more)) } }
                        }))
                    }
                }
                @if let Some(s) = &v.events { (section(s, you)) }
                @if let Some(s) = &v.children { (section(s, you)) }
            }
            div.col {
                (section(&v.notes, you))
                (section(&v.logs, you))
                @if let Some(s) = &v.said { (section(s, you)) }
                @if !v.changes.is_empty() {
                    div.sec data-role=(role::PJ_CHANGES) {
                        (bunch("changes", words::PJ_CHANGES, &words::pj_changes(v.changes.len(), v.changes_full), None, false, rows(&v.changes, you)))
                    }
                }
            }
        }
    }
}
