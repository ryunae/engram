//! 원고 이어 보기, 자료집 화면, 자료 칸의 HTML(2026-12-29 옛 화면 `/write` 에서 옮김). 내용과 .md·.json 은 `crate::ms_read`,
//! `crate::ms_lib` 다.
//!
//! 새 부품을 만들지 않고 공용 부품을 쓴다: 누르면 가는 줄(`link_row`), 접는 묶음(`bunch`), 고르기 목록(`pick_list`), 입력 칸(`field`),
//! 고르기 칸(`choice`), 링크 칩(`.chips.links`), 읽기 본문(`.msbody`), 위 머리(`parts::ms::head`).

use super::ms::{head, meta};
use super::*;
use crate::ledger::{Choice, won};
use crate::ms::MsView;
use crate::ms_lib::{BookLib, PieceLib, SHEET_ROLES, Sheet, ShelfView};
use crate::ms_read::Reading;

/// 이어 보기로 가는 칩 하나.
pub fn read_link(href: &str, label: &str) -> Html {
    html! {
        nav.chips.links.msrl data-role=(role::MS_READ_LINK) aria-label=(label) {
            a.c href=(href) { (icon(Icon::Book, Size::Small)) span { (label) } }
        }
    }
}

/// 시트 한 줄. 종류로 묶은 곳(자료집 화면)은 둘째 줄에 종류를 다시 적지 않는다.
fn sheet_row(x: &Sheet, with_role: bool) -> Html {
    html! {
        div data-role=(role::MS_SHEET) data-id=(x.id) {
            (link_row(&x.href, html! { span.mt { span.t { (x.title) } (meta(&x.meta(with_role))) } }))
        }
    }
}

fn save_button(a: &Act) -> Html {
    html! {
        div.acts {
            button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                (icon(Icon::Accept, Size::Row)) span { (a.label()) }
            }
        }
    }
}

// --- 이어 보기 ---

pub fn reading(v: &MsView, r: &Reading) -> Html {
    let (book_title, book_href) = v.book.as_ref().map_or(("", ""), |b| (b.1.as_str(), b.2.as_str()));
    // 원고 전체면 제목이 「이어 보기」라 둘째 줄에 다시 적지 않는다
    let count = words::ms_count(r.pieces, &won(r.chars));
    let sub = if r.title == words::MS_READ { vec![count] } else { vec![words::MS_READ.to_owned(), count] };
    html! {
        (head((book_title, book_href), &r.title, &sub, false))
        div.mread data-role=(role::MS_READ) {
            @if r.items.is_empty() { p.empty { (words::MS_READ_EMPTY) } }
            @if let Some(h) = &r.first {
                p.hint { span { (words::ms_skipped(r.skipped)) } a.tl href=(h) { (words::MS_READ_FIRST) } }
            }
            @for p in &r.items {
                article.mrp id={ "r" (p.id) } data-role=(role::MS_PIECE) data-id=(p.id) data-depth=(p.depth) {
                    header {
                        @if p.head { h2 { a href=(p.href) { (p.title) } } } @else { h3 { a href=(p.href) { (p.title) } } }
                        @if p.chars > 0 { span.m { (words::ms_chars(&won(p.chars))) } }
                    }
                    @if !p.body.trim().is_empty() { div.msbody { (p.body) } }
                }
            }
            @if let Some(h) = &r.next {
                div.acts.mrnext {
                    a.b href=(h) rel="next" { span { (words::MS_READ_MORE) } (icon(Icon::Chev, Size::Row)) }
                    span.m { (words::ms_left(r.left)) }
                }
            }
        }
    }
}

// --- 자료집 화면 ---

pub fn shelf(v: &MsView, x: &ShelfView, you: &You) -> Html {
    let title = v.book.as_ref().map_or("", |b| b.1.as_str());
    let roles = [Choice { label: "", opts: SHEET_ROLES.iter().map(|(r, _)| ((*r).to_owned(), words::ms_role(r).to_owned())).collect() }];
    html! {
        (head((words::MS, crate::views::ms::PATH), title, &[words::MS_SHELVES.to_owned()], false))
        @if x.groups.is_empty() { section.sec { p.empty { (words::MS_SHELF_EMPTY) } } }
        @for (kind, list) in &x.groups {
            section.sec aria-labelledby={ "h-ms-" (kind) } data-role=(role::MS_SHELF) data-kind=(kind) {
                h2 id={ "h-ms-" (kind) } { (words::ms_role(kind)) small { (list.len()) } }
                div.mlist { @for s in list { (sheet_row(s, false)) } }
            }
        }
        @if let Some(a) = x.add.as_ref().filter(|a| usable(Some(&a.act), you).is_some()) {
            section.sec aria-labelledby="h-ms-sheet-add" {
                h2 id="h-ms-sheet-add" { (words::MS_SHEET_ADD) }
                form.edit method="post" action=(a.act.path) data-role=(role::MS_SHEET_ADD) {
                    (hidden(&a.act))
                    input type="hidden" name="key" value=(a.key);
                    div.two {
                        (field(words::MS_F_TITLE, "title", "", crate::ms::TITLE_MAX, None, true))
                        (choice(words::MS_F_KIND, "role", "", &roles, a.role, true))
                    }
                    div.acts {
                        button.b.p type="submit" data-role=(role::ACTION) data-action=(a.act.action.name) {
                            (icon(Icon::Add, Size::Row)) span { (a.act.label()) }
                        }
                    }
                }
            }
        }
    }
}

// --- 차례의 자료집 칸, 글 화면의 자료 칸 ---

pub fn book_lib(l: &BookLib, you: &You) -> Html {
    let act = l.act.as_ref().filter(|a| usable(Some(a), you).is_some());
    html! {
        section.sec aria-labelledby="h-ms-lib" data-role=(role::MS_LIB) {
            h2 id="h-ms-lib" { (words::MS_SHELVES) }
            @if l.shelves.is_empty() { p.empty { (words::MS_SHELVES_NONE) } }
            div.mlist {
                @for b in &l.shelves {
                    div data-role=(role::MS_SHELF) data-id=(b.id) {
                        (link_row(&b.href, html! { span.mt { span.t { (b.title) } (meta(&b.meta())) } }))
                    }
                }
            }
            @if !l.local.is_empty() {
                (bunch("local", words::MS_LOCAL, &l.local.len().to_string(), None, false, html! {
                    div.mlist { @for s in &l.local { (sheet_row(s, true)) } }
                }))
            }
            @if let Some(a) = act {
                (bunch("shelves", words::MS_SHELVES_PICK, "", None, false, html! {
                    form.edit method="post" action=(a.path) data-role=(role::MS_SHELVES) {
                        (hidden(a))
                        (pick_list("", None, &l.picks, ""))
                        (save_button(a))
                    }
                }))
            }
        }
    }
}

pub fn piece_lib(l: &PieceLib, you: &You) -> Html {
    let act = l.act.as_ref().filter(|a| usable(Some(a), you).is_some());
    html! {
        section.sec aria-labelledby="h-ms-plib" data-role=(role::MS_LIB) {
            h2 id="h-ms-plib" { (words::MS_LIB) @if !l.linked.is_empty() { small { (l.linked.len()) } } }
            @if l.linked.is_empty() { p.empty { (words::MS_LIB_NONE) } }
            div.mlist { @for s in &l.linked { (sheet_row(s, true)) } }
            @if let Some(a) = act {
                (bunch("sheets", words::MS_LIB_PICK, &l.all.to_string(), None, false, html! {
                    form.edit method="post" action=(a.path) data-role=(role::MS_SHEETS) {
                        (hidden(a))
                        @for (kind, picks) in &l.groups { (pick_list(words::ms_role(kind), None, picks, "")) }
                        (save_button(a))
                    }
                }))
            }
        }
    }
}
