//! 주간 리뷰 화면(`/about/_review`, 2026-12-29 옛 화면에서 옮김)의 머리와 아래 링크 줄. 내용과 .md·.json 은 `crate::views::review` 다.
//!
//! 새 부품을 만들지 않고 공용 부품을 쓴다: 앞뒤로 넘기는 줄(`.step`, 앞날의 주는 없어 다음 단추가 빠질 수 있다), 요약(`sum_line`),
//! 누르는 줄(`link_row`). 끝낸 일, 밀린 일, 회고는 공용 구역(`section`)이 그린다.

use super::*;
use crate::views::review::{ReviewHead, ReviewPart};

fn head(h: &ReviewHead) -> Html {
    let this_week = h.this_week.as_ref().map(|u| html! { a.b href=(u) { (words::RV_THIS) } });
    html! {
        section.sec.rvw data-role=(role::REVIEW) data-from=(h.from) data-to=(h.to) aria-label=(words::RV_TITLE) {
            // 공용 앞뒤 줄과 같은 모양. 이번 주를 볼 때는 다음 주가 앞날이라 단추가 없다
            div.step data-role=(role::STEP) {
                a.b.ico.prev href=(h.prev.1) rel="prev" aria-label=(h.prev.0) { (icon(Icon::Chev, Size::Row)) }
                h2 { (h.range) }
                @if let Some((label, url)) = &h.next {
                    a.b.ico href=(url) rel="next" aria-label=(label) { (icon(Icon::Chev, Size::Row)) }
                }
            }
            (sum_line(&h.sums.iter().map(|(k, v)| (*k, v.clone())).collect::<Vec<_>>(), this_week))
        }
    }
}

fn links(l: &[(&'static str, String)]) -> Html {
    html! {
        section.sec data-role=(role::RV_LINKS) aria-label=(words::RV_WRITE) {
            div.plines {
                @for (t, u) in l {
                    div.pline.run { (link_row(u, html! { span { (t) } })) }
                }
            }
        }
    }
}

pub fn view(p: &ReviewPart) -> Html {
    match p {
        ReviewPart::Head(h) => head(h),
        ReviewPart::Links(l) => links(l),
    }
}
