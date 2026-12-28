//! 원고 스냅샷 화면과 글 화면 아래 칩 줄의 HTML(2026-12-29 옛 화면 스냅샷 칸에서 옮김). 내용과 .md·.json 은 `crate::ms_snap`.
//!
//! 새 부품을 만들지 않고 공용 부품을 쓴다: 위 머리(`parts::ms::head`), 링크 칩(`.chips.links`, `chip_links`), 비교 조각
//! (`notes::pieces_html`, 노트 버전 비교와 같다), 읽기 본문(`.msbody`), 입력 칸(`field`), 동작 단추(`act_button`), 접는 묶음(`bunch`),
//! 누르면 가는 줄(`link_row`).

use super::ms::{head, meta};
use super::*;
use crate::ms_snap::{LABEL_MAX, Shown, SnapView};

/// 글 화면 아래 칩 줄: 여기부터 이어 보기, 스냅샷.
pub fn piece_links(read: Option<&str>, snaps: Option<&str>) -> Html {
    html! {
        nav.chips.links.msrl aria-label=(words::MS_PIECE_MORE) {
            @if let Some(h) = read {
                a.c href=(h) data-role=(role::MS_READ_LINK) { (icon(Icon::Book, Size::Small)) span { (words::MS_READ_HERE) } }
            }
            @if let Some(h) = snaps {
                a.c href=(h) data-role=(role::MS_SNAP_LINK) { (icon(Icon::Later, Size::Small)) span { (words::MS_SNAPS) } }
            }
        }
    }
}

fn label_form(a: &Act, value: &str, what: &'static str, ic: Icon) -> Html {
    html! {
        form.edit method="post" action=(a.path) data-role=(what) {
            (hidden(a))
            (field(words::MS_F_SNAP_NAME, "label", value, LABEL_MAX, None, false))
            div.acts {
                button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) { (icon(ic, Size::Row)) span { (a.label()) } }
            }
        }
    }
}

fn shown(s: &Shown, you: &You) -> Html {
    html! {
        section.sec data-role=(role::MS_SNAP) data-id=(s.row.id) data-mode=(if s.read { "read" } else { "compare" }) aria-labelledby="h-ms-snap" {
            h2 id="h-ms-snap" { (s.row.name()) small { (s.row.meta().join(" | ")) } }
            (chip_links(&s.tabs, role::MS_SNAP_TABS))
            @if s.read {
                @if s.body.trim().is_empty() { p.empty { (words::MS_SNAP_BLANK) } } @else { div.msbody { (s.body) } }
                @if s.cut { p.hint.warn { (icon(Icon::Warn, Size::Small)) span { (words::MS_SNAP_CUT) } } }
            } @else if s.same {
                p.empty { (words::MS_SNAP_SAME) }
            } @else {
                (crate::notes::pieces_html(&s.pieces))
            }
            @if let Some(a) = usable(s.restore.as_ref(), you) {
                div.acts { (act_button(a)) }
            }
            @if let Some(a) = usable(s.rename.as_ref(), you) {
                (bunch("snap-name", words::MS_ACT_SNAP_NAME, "", None, false, label_form(a, &s.row.label, role::MS_SNAP_NAME, Icon::Edit)))
            }
        }
    }
}

pub fn snaps(x: &SnapView, you: &You) -> Html {
    html! {
        (head((x.title.as_str(), x.back.as_str()), words::MS_SNAPS, &[], false))
        div.mssnap data-role=(role::MS_SNAPS) data-id=(x.id) data-keep-query="snap read" {
            @if let Some(s) = &x.shown { (shown(s, you)) }
            @if let Some(a) = usable(x.save.as_ref(), you) {
                section.sec aria-labelledby="h-ms-snap-new" {
                    h2 id="h-ms-snap-new" { (words::MS_SNAP_NEW) }
                    (label_form(a, "", role::MS_SNAP_SAVE, Icon::Accept))
                }
            }
            section.sec aria-labelledby="h-ms-snaps" {
                h2 id="h-ms-snaps" { (words::MS_SNAP_LIST) small { (x.rows.len()) } }
                @if x.rows.is_empty() { p.empty { (words::MS_SNAP_EMPTY) } }
                div.mlist {
                    @for r in &x.rows {
                        div data-role=(role::MS_SNAP_ROW) data-id=(r.id) data-on=[r.on.then_some("1")] {
                            (link_row(&r.href, html! { span.mt { span.t { (r.name()) } (meta(&r.meta())) } }))
                        }
                    }
                }
            }
        }
    }
}
