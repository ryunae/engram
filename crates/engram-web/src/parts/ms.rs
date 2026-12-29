//! 원고 화면(`/write`, 2026-12-28)의 HTML. 내용과 .md·.json 은 `crate::ms` 다.
//!
//! 새 부품을 만들지 않고 공용 부품을 쓴다: 누르면 가는 줄(`link_row`), 접는 묶음(`bunch`), 입력 칸(`field`), 고르기 칸(`choice`),
//! 글자 칸(`.fld .area`), 쪽 넘기기 모양(`nav.turn`), 링크 칩(`.chips.links`), 예외 배지(`warn_badge`), 옛 화면 링크 줄(`old_links`).

use super::*;
use crate::ledger::Choice;
use crate::ms::{self as m, AddForm, BookRow, Edit, FileLink, Line, Move, MsView, Page, Piece, Toc};

pub fn view(v: &MsView, you: &You) -> Html {
    let kind = match &v.page {
        Page::Books { .. } => "books",
        Page::Toc(_) => "toc",
        Page::Piece(_) => "piece",
        Page::Read(_) => "read",
        Page::Shelf(_) => "shelf",
        Page::Snaps(_) => "snapshots",
    };
    html! {
        article.ms data-role=(role::MS) data-page=(kind) data-book=[v.book.as_ref().map(|b| b.0.as_str())] {
            @match &v.page {
                Page::Books { rows, kept, shelves } => (books(rows, kept, shelves)),
                Page::Toc(t) => (toc(v, t, you)),
                Page::Piece(p) => (piece(v, p, you)),
                Page::Read(r) => (super::ms_more::reading(v, r)),
                Page::Shelf(x) => (super::ms_more::shelf(v, x, you)),
                Page::Snaps(x) => (super::ms_snap::snaps(x, you)),
            }
            @if !v.old.is_empty() { footer.lhd { (old_links(words::MS_OLD, &v.old)) } }
        }
    }
}

pub(super) fn meta(items: &[String]) -> Html {
    html! {
        @if !items.is_empty() {
            span.m {
                @for (i, x) in items.iter().enumerate() {
                    @if i > 0 { span.sep aria-hidden="true" { " | " } }
                    span { (x) }
                }
            }
        }
    }
}

// --- 원고 목록 ---

fn book_row(r: &BookRow) -> Html {
    html! {
        div data-role=(role::MS_BOOK) data-id=(r.id) {
            (link_row(&r.href, html! { span.mt { span.t { (r.title) } (meta(&r.meta)) } }))
        }
    }
}

fn books(rows: &[BookRow], kept: &[BookRow], shelves: &[BookRow]) -> Html {
    html! {
        section.sec aria-labelledby="h-ms-books" {
            h2 id="h-ms-books" { (words::MS) }
            @if rows.is_empty() && kept.is_empty() { p.empty { (words::MS_EMPTY) } }
            div.mlist { @for r in rows { (book_row(r)) } }
            @if !kept.is_empty() {
                (bunch("kept", words::MS_KEPT, &kept.len().to_string(), None, false, html! {
                    div.mlist { @for r in kept { (book_row(r)) } }
                }))
            }
        }
        @if !shelves.is_empty() {
            section.sec aria-labelledby="h-ms-shelves" data-role=(role::MS_SHELVES) {
                h2 id="h-ms-shelves" { (words::MS_SHELVES) }
                div.mlist {
                    @for r in shelves {
                        div data-role=(role::MS_SHELF) data-id=(r.id) {
                            (link_row(&r.href, html! { span.mt { span.t { (r.title) } (meta(&r.meta)) } }))
                        }
                    }
                }
            }
        }
    }
}

// --- 차례 ---

/// 위 머리: 올라가는 길(원고 목록이나 차례)과 제목, 둘째 줄.
pub(super) fn head(up: (&str, &str), title: &str, items: &[String], out: bool) -> Html {
    html! {
        header.mshd {
            a.lk.up href=(up.1) { (icon(Icon::Chev, Size::Small)) span { (up.0) } }
            h1 { (title) }
            @if !items.is_empty() || out {
                p.m {
                    (meta(items))
                    @if out { (warn_badge(words::MS_OUT)) }
                }
            }
        }
    }
}

fn line(l: &Line) -> Html {
    line_as(l, role::MS_LINE)
}

/// 차례 줄 모양(휴지통 줄은 다른 이름표로, 차례 줄과 섞이지 않게).
fn line_as(l: &Line, role_name: &str) -> Html {
    let depth = l.depth.min(4);
    html! {
        li class={ "d" (depth) @if l.sel { " sel" } } data-role=(role_name) data-id=(l.id) data-depth=(l.depth) data-kind=(l.role)
            aria-current=[l.sel.then_some("true")] {
            (link_row(&l.href, html! {
                span.mt.head[l.head] { span.t { (l.title) } (meta(&l.meta)) }
                @if l.out { (warn_badge(words::MS_OUT)) }
            }))
        }
    }
}

/// 파일로 받기 칸. 차례와 글 하나가 한 화면에 같이 보일 수 있어(넓은 화면 두 칸) 제목 id 를 따로 받는다.
fn files(title: &str, head: &str, f: &[FileLink]) -> Html {
    html! {
        section.sec aria-labelledby=(head) {
            h2 id=(head) { (title) }
            nav.chips.links data-role=(role::MS_FILES) aria-label=(title) {
                @for x in f { a.c href=(x.href) download data-format=(x.code) { span { (x.label) } } }
            }
        }
    }
}

fn add_form(a: &AddForm) -> Html {
    let kinds = [Choice { label: "", opts: m::NEW_ROLES.iter().map(|r| ((*r).to_owned(), words::ms_role(r).to_owned())).collect() }];
    let places = [Choice { label: "", opts: a.places.clone() }];
    html! {
        form.edit method="post" action=(a.act.path) data-role=(role::MS_ADD) {
            (hidden(&a.act))
            input type="hidden" name="key" value=(a.key);
            (field(words::MS_F_TITLE, "title", &a.title, m::TITLE_MAX, None, true))
            div.two {
                (choice(words::MS_F_KIND, "kind", "", &kinds, a.kind, true))
                (choice(words::MS_F_WHERE, "place", "", &places, &a.place, true))
            }
            div.acts {
                button.b.p type="submit" data-role=(role::ACTION) data-action=(a.act.action.name) {
                    (icon(Icon::Add, Size::Row)) span { (a.act.label()) }
                }
            }
        }
    }
}

fn toc(v: &MsView, t: &Toc, you: &You) -> Html {
    let title = v.book.as_ref().map_or("", |b| b.1.as_str());
    html! {
        (head((words::MS, crate::views::ms::PATH), title, &[], false))
        section.sec aria-labelledby="h-ms-toc" {
            h2 id="h-ms-toc" { (words::MS_TOC) small { (words::ms_count(t.pieces, &crate::ledger::won(t.chars))) } }
            @if t.lines.is_empty() { p.empty { (words::MS_TOC_EMPTY) } }
            ol.mtoc { @for l in &t.lines { (line(l)) } }
            @if t.pieces > 0 { (super::ms_more::read_link(&t.read, words::MS_READ)) }
        }
        // 새 글 양식은 접어 둔다(차례가 먼저 보이게). 고쳐 보낼 제목이 남아 돌아오면 펼친다
        @if let Some(a) = t.add.as_ref().filter(|a| usable(Some(&a.act), you).is_some()) {
            section.sec aria-label=(words::MS_ADD) { (bunch("ms-add", words::MS_ADD, "", None, !a.title.is_empty(), add_form(a))) }
        }
        @if let Some(l) = &t.lib { (super::ms_more::book_lib(l, you)) }
        @if !t.files.is_empty() { (files(words::MS_FILES, "h-ms-files", &t.files)) }
        @if !t.trash.is_empty() {
            section.sec aria-label=(words::MS_TRASH) data-role=(role::MS_TRASH) {
                (bunch("trash", words::MS_TRASH, &t.trash.len().to_string(), None, false, html! {
                    ol.mtoc { @for l in &t.trash { (line_as(l, role::MS_TRASH_LINE)) } }
                }))
            }
        }
    }
}

// --- 글 하나 ---

/// 글자 칸. 첫 줄바꿈은 HTML 이 버리니 하나 더 둔다(본문이 줄바꿈으로 시작해도 그대로 저장되게).
fn area(name: &str, label: &str, value: &str, max: usize, rows: u8, class: &str) -> Html {
    html! {
        label.fld {
            span.lb { (label) }
            textarea class={ "area " (class) } name=(name) rows=(rows) maxlength=(max) {
                @if value.starts_with('\n') { "\n" }
                (value)
            }
        }
    }
}

/// 본문을 고치지 못하면(길거나 다 읽지 못함) 본문 칸 자리에 까닭과 읽기 본문을 둔다.
/// 시트(`sheet`)는 제목과 본문만 고친다(줄거리, 진행, 원고에 넣기는 원고 글의 칸이다).
fn edit_form(e: &Edit, locked: Option<&'static str>, read: &str, sheet: bool) -> Html {
    let mut st: Vec<(String, String)> = m::STATUSES.iter().map(|x| ((*x).to_owned(), (*x).to_owned())).collect();
    // 옛 글의 다른 진행 값은 그대로 고를 수 있게 둔다(저장해도 지우지 않게)
    if !e.status.is_empty() && !m::STATUSES.contains(&e.status.as_str()) {
        st.push((e.status.clone(), e.status.clone()));
    }
    let status = [Choice { label: "", opts: st }];
    let include =
        [Choice { label: "", opts: [m::INCLUDE_IN, m::INCLUDE_OUT].iter().map(|x| ((*x).to_owned(), (*x).to_owned())).collect() }];
    html! {
        form.edit method="post" action=(e.act.path) data-role=(role::MS_EDIT) {
            (hidden(&e.act))
            (field(words::MS_F_TITLE, "title", &e.title, m::TITLE_MAX, None, true))
            @if !sheet {
                (area("synopsis", words::MS_F_SYNOPSIS, &e.synopsis, m::SYNOPSIS_MAX, 3, "syn"))
                div.two {
                    (choice(words::MS_F_STATUS, "scene_status", words::MS_NO_STATUS, &status, &e.status, false))
                    (choice(words::MS_F_INCLUDE, "include", "", &include, &e.include, true))
                }
            }
            @if let Some(b) = &e.body {
                (area("body", words::MS_F_BODY, b, m::BODY_MAX, 18, "mstext"))
            } @else {
                div.fld {
                    span.lb { (words::MS_F_BODY) }
                    @if let Some(why) = locked { p.hint.warn { (icon(Icon::Warn, Size::Small)) span { (words::ms_say(why)) } } }
                    @if !read.is_empty() { div.msbody { (read) } }
                }
            }
            div.acts {
                button.b.p type="submit" data-role=(role::ACTION) data-action=(e.act.action.name) {
                    (icon(Icon::Accept, Size::Row)) span { (e.act.label()) }
                }
            }
        }
    }
}

fn move_form(mv: &Move, you: &You) -> Html {
    let slots = [Choice { label: "", opts: mv.slots.clone() }];
    let near: Vec<&Act> = mv.up.iter().chain(mv.down.iter()).filter(|a| usable(Some(a), you).is_some()).collect();
    html! {
        div data-role=(role::MS_MOVE) {
            @if !near.is_empty() { div.acts { @for a in near { (act_button(a)) } } }
            form.edit method="post" action=(mv.to.path) {
                (hidden(&mv.to))
                (choice(words::MS_F_TO, "to", "", &slots, &mv.here, true))
                div.acts {
                    button.b.p type="submit" data-role=(role::ACTION) data-action=(mv.to.action.name) { span { (mv.to.label()) } }
                }
            }
        }
    }
}

fn piece(v: &MsView, p: &Piece, you: &You) -> Html {
    let (book_title, book_href) = v.book.as_ref().map_or(("", ""), |b| (b.1.as_str(), b.2.as_str()));
    let edit = p.edit.as_ref().filter(|e| usable(Some(&e.act), you).is_some());
    let moving = p.moving.as_ref().filter(|mv| usable(Some(&mv.to), you).is_some());
    let meta: Vec<String> = if edit.is_some() || p.status.is_empty() {
        p.meta.clone()
    } else {
        std::iter::once(p.status.clone()).chain(p.meta.iter().cloned()).collect()
    };
    let trash = p.trash.as_ref().filter(|a| usable(Some(a), you).is_some());
    html! {
        (head((book_title, book_href), &p.title, &meta, p.out))
        // 휴지통의 글: 되살리기를 맨 위에(차례와 앞뒤 넘기기에서 빠져 있다)
        @if p.gone {
            div.mpc data-role=(role::MS_GONE) {
                p.hint.warn { (icon(Icon::Warn, Size::Small)) span { (words::MS_IN_TRASH) } }
                @if let Some(a) = trash { div.acts { (act_button(a)) } }
            }
        }
        div.mpc data-id=(p.id) data-version=(p.version) {
            @if let Some(e) = edit {
                (edit_form(e, p.locked, &p.body, p.sheet))
            } @else {
                @if !p.synopsis.is_empty() { p.msyn { (p.synopsis) } }
                @if let Some(why) = p.locked { p.hint.warn { (icon(Icon::Warn, Size::Small)) span { (words::ms_say(why)) } } }
                @if !p.body.is_empty() { div.msbody { (p.body) } }
            }
            @if p.prev.is_some() || p.next.is_some() {
                nav.turn data-role=(role::MS_TURN) aria-label=(words::MS_TOC) {
                    @if let Some((h, t)) = &p.prev {
                        a.b.prev href=(h) rel="prev" title=(t) { (icon(Icon::Chev, Size::Row)) span { (words::MS_PREV) } }
                    }
                    @if let Some((h, t)) = &p.next {
                        a.b.next href=(h) rel="next" title=(t) { span { (words::MS_NEXT) } (icon(Icon::Chev, Size::Row)) }
                    }
                }
            }
        }
        @if p.read.is_some() || p.snaps.is_some() { div.mpc { (super::ms_snap::piece_links(p.read.as_deref(), p.snaps.as_deref())) } }
        @if let Some(l) = &p.lib { (super::ms_more::piece_lib(l, you)) }
        @if let Some(mv) = moving {
            section.sec aria-label=(words::MS_MOVE) {
                (bunch("move", words::MS_MOVE, "", None, false, move_form(mv, you)))
            }
        }
        @if !p.files.is_empty() { (files(words::MS_FILES_ONE, "h-ms-pfiles", &p.files)) }
        @if let Some(a) = trash.filter(|_| !p.gone) {
            section.sec aria-label=(a.label()) data-role=(role::MS_TRASH) { div.acts { (act_button(a)) } }
        }
    }
}
