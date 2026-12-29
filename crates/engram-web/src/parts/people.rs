//! 사람과 장소(`/people`, `/people/<번호>`, 2026-12-29 옛 화면에서 옮김)의 HTML. 내용과 .md·.json 은 `views::people`,
//! 쓰기는 `crate::people_write` 다.
//!
//! 프로젝트 화면과 같은 공용 부품을 쓴다: 머리(`.nhd`), 칩 줄(`chip_links`), 한 줄 넣기 칸(`add_line`), 줄(`row`), 접는 묶음(`bunch`),
//! 구역(`section`), 항목 화면 머리(`.ihd`)와 칸 줄(`.flds`), 입력 칸(`field`), 고르기 칸(`choice`), 글 칸(`text_area`), 두 줄기(`.pwrap`).

use super::projects::text_area;
use super::*;
use crate::views::people::{EditForm, ListView, MEMO_MAX, NAME_MAX, PageView, Who};

fn rows(list: &[Row], you: &You) -> Html {
    html! { div.rows.nt { @for r in list { (row(r, you)) } } }
}

/// 목록 한 장(한 종류). 넓은 화면 사람 화면의 왼쪽 칸도 같은 부품이다.
pub(crate) fn list(v: &ListView, you: &You) -> Html {
    let new = usable(v.new.as_ref(), you);
    html! {
        section.sec.nlist.plist data-role=(role::PEOPLE) data-kind=(v.who.code()) aria-labelledby="h-people" {
            div.nhd { h2 id="h-people" { (v.who.word()) small { (v.live) } } }
            nav aria-label=(words::WHO_KINDS) { (chip_links(&v.chips, role::WHO_KINDS)) }
            @if let Some(a) = new { (add_line(a, None, role::WHO_NEW, v.who.placeholder(), v.who.placeholder())) }
            div data-role=(role::WHO_ROWS) {
                @if v.rows.is_empty() { p.empty { (v.who.empty()) } }
                (rows(&v.rows, you))
            }
            @if !v.kept.is_empty() {
                div data-role=(role::WHO_KEPT) {
                    (bunch("kept", words::WHO_KEPT, &v.kept.len().to_string(), None, v.kept.iter().any(|r| r.sel), rows(&v.kept, you)))
                }
            }
        }
    }
}

fn edit_form(e: &EditForm) -> Html {
    let statuses = vec![crate::ledger::Choice { label: "", opts: e.statuses.iter().map(|x| (x.clone(), x.clone())).collect() }];
    html! {
        form.edit method="post" action=(e.act.path) data-role=(role::WHO_EDIT) {
            (hidden(&e.act))
            (field(words::PJ_NAME, "name", &e.name, NAME_MAX, None, true))
            (choice(words::PJ_STATUS, "status", "", &statuses, &e.status, true))
            @if let Some(o) = &e.org {
                (choice(words::WHO_ORG, "org", words::WHO_NO_ORG, &[
                    crate::ledger::Choice { label: words::WHO_ORG_CLIENTS, opts: o.clients.clone() },
                    crate::ledger::Choice { label: words::WHO_ORG_PROJECTS, opts: o.projects.clone() },
                ], &o.now, false))
            }
            (text_area(words::WHO_MEMO, "memo", &e.memo, 4, MEMO_MAX, false, true))
            div.acts {
                button.b.p type="submit" data-role=(role::ACTION) data-action=(e.act.action.name) { (icon(Icon::Accept, Size::Row)) span { (words::ITEM_SAVE) } }
                a.b href=(e.cancel) { (icon(Icon::Reject, Size::Row)) span { (words::ITEM_CANCEL) } }
            }
        }
    }
}

/// 사람(장소) 화면 하나. 머리와 정보 칸, 동작 줄(또는 연 양식), 그 아래 두 줄기(할 일과 일정 | 노트와 기록). 장소는 일정이 먼저다.
pub(crate) fn page(v: &PageView, you: &You) -> Html {
    let events = html! { @if let Some(s) = &v.events { (section(s, you)) } };
    html! {
        article.item.proj data-role=(role::PERSON) data-id=(v.id) data-kind=(v.who.kind().code()) data-version=(v.version) {
            header.ihd {
                span.ki title=(v.who.word()) { (icon(v.who.icon(), Size::Row)) }
                div {
                    h1 { (v.name) }
                    @if !v.meta.is_empty() {
                        p.m { @for (i, m) in v.meta.iter().enumerate() { @if i > 0 { span.sep aria-hidden="true" { " | " } } span { (m) } } }
                    }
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
                div.acts data-role=(role::WHO_ACTS) {
                    @if let Some(h) = &v.edit_href {
                        a.b.p href=(h) data-role=(role::ACTION) data-action="who_set" { (icon(Icon::Edit, Size::Row)) span { (words::PJ_EDIT_OPEN) } }
                    }
                    @if let Some(o) = &v.old { a.b href=(o) { (icon(Icon::Open, Size::Row)) span { (words::ITEM_OPEN_OLD) } } }
                }
            }
        }
        div.pwrap data-role=(role::WHO_COLS) {
            div.col {
                @if v.who == Who::Place { (events) }
                (section(&v.tasks, you))
                @if !v.done.is_empty() {
                    div.sec data-role=(role::WHO_DONE) {
                        (bunch("done", words::PJ_DONE_FOLD, &(v.done.len() + v.done_more).to_string(), None, false, html! {
                            (rows(&v.done, you))
                            @if v.done_more > 0 { p.more data-role=(role::MORE) { (words::more(v.done_more)) } }
                        }))
                    }
                }
                @if v.who == Who::Person { (events) }
            }
            div.col {
                @if let Some(s) = &v.notes { (section(s, you)) }
                @if let Some(s) = &v.said { (section(s, you)) }
                @if !v.changes.is_empty() {
                    div.sec data-role=(role::WHO_CHANGES) {
                        (bunch("changes", words::PJ_CHANGES, &words::pj_changes(v.changes.len(), v.changes_full), None, false, rows(&v.changes, you)))
                    }
                }
            }
        }
    }
}
