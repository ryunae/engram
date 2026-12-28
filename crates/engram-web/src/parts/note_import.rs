//! 노트 파일 가져오기 화면(`/notes/import`, 2026-12-29 옛 화면에서 옮김)의 HTML. 내용과 .md·.json, 쓰기는 `crate::note_import` 다.
//!
//! 새 부품을 만들지 않고 공용 부품을 쓴다: 여러 파일 고르기 칸(`files_field`), 입력 칸(`field`), 누르는 줄(`link_row`).
//! 가져온 뒤에는 위에 가져온 노트(누르면 그 노트)와 건너뛴 파일(까닭)을 두고, 아래에 다시 고르는 양식을 둔다.

use super::*;
use crate::note_import::{ACCEPT, CHARS_MAX, FILES_MAX, FileRow, ImportView};

fn got_row(r: &FileRow, href: &str) -> Html {
    html! {
        div data-role=(role::NI_ROW) data-state=(r.state.code()) {
            (link_row(href, html! { span.rt { span.t { (r.title) } (ms::meta(&r.meta())) } }))
        }
    }
}

fn left_row(r: &FileRow) -> Html {
    html! {
        div data-role=(role::NI_ROW) data-state=(r.state.code()) {
            p.tagl { b { (r.name) } (ms::meta(&r.meta())) }
        }
    }
}

pub fn view(v: &ImportView, you: &You) -> Html {
    let got: Vec<(&FileRow, String)> = v.rows.iter().filter_map(|r| r.href().map(|h| (r, h))).collect();
    let left: Vec<&FileRow> = v.rows.iter().filter(|r| r.id.is_none()).collect();
    html! {
        div.notes data-role=(role::NOTE_IMPORT) {
            @if !got.is_empty() {
                section.sec data-role=(role::NI_GOT) aria-labelledby="h-ni-got" {
                    h2 id="h-ni-got" { (words::NI_GOT) small { (got.len()) } }
                    div.mlist { @for (r, h) in &got { (got_row(r, h)) } }
                }
            }
            @if !left.is_empty() {
                section.sec data-role=(role::NI_LEFT) aria-labelledby="h-ni-left" {
                    h2 id="h-ni-left" { (words::NI_LEFT) small { (left.len()) } }
                    div.frows { @for r in &left { (left_row(r)) } }
                }
            }
            section.sec aria-labelledby="h-ni" {
                h2 id="h-ni" { (words::NI_TITLE) }
                @if let Some(a) = usable(v.act.as_ref(), you) {
                    form.edit method="post" action=(a.path) enctype="multipart/form-data" data-role=(role::NI_FORM) {
                        (hidden(a))
                        (files_field(words::NI_FILES, "files", ACCEPT, Some(&words::ni_hint(FILES_MAX, CHARS_MAX))))
                        (field(words::ITEM_TAGS_LABEL, "tags", &v.tags, crate::views::item::TAGS_TEXT_MAX, Some(words::ITEM_TAGS_HINT), false))
                        div.acts {
                            button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                                (icon(Icon::Add, Size::Row)) span { (a.label()) }
                            }
                        }
                    }
                } @else {
                    p.empty { (words::reason(you.read_only.unwrap_or("human_only"))) }
                }
            }
        }
    }
}
