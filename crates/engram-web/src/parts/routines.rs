//! 루틴 화면(`/about/_routines`, 2026-12-29 옛 화면에서 옮김)의 HTML. 내용과 .md·.json, 쓰기는 `crate::routines` 다.
//!
//! 공용 부품을 쓴다: 오늘 줄은 할 일 줄(`.rows.nt .row`)과 그 앞 둥근 칸(`.ck`), 루틴 줄은 누르면 아래로 펼치는 줄(`fold_line`),
//! 입력 칸(`field`), 동작 단추(`act_button`). 요일 고르기(`day_picks`)는 여기서 처음 만든 공용 부품이다.

use super::*;
use crate::routines::{Check, NAME_MAX, Routine, RoutinesView};

fn submit(a: &Act, ic: Icon) -> Html {
    html! {
        button.b.p[a.primary] type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
            (icon(ic, Size::Row)) span { (a.label()) }
        }
    }
}

/// 요일 고르기(공용 부품). 일곱 칸이 한 줄이고 칸마다 누르는 칸은 44 이상이다. 고른 요일은 `name=1`(월)~`name=7`(일)로 간다.
pub(crate) fn day_picks(name: &str, on: &[u8]) -> Html {
    html! {
        fieldset.dpk data-role=(role::DAY_PICKS) {
            legend { (words::RT_DAYS_LABEL) }
            div.ds {
                @for (i, w) in words::RT_DAYS.iter().enumerate() {
                    @let n = u8::try_from(i + 1).unwrap_or(1);
                    label {
                        input type="checkbox" name=(name) value=(n) checked[on.contains(&n)];
                        span { (w) }
                    }
                }
            }
        }
    }
}

/// 오늘 한 줄. 앞 둥근 칸을 누르면 했음과 풀기가 바뀐다(줄마다 양식 하나).
fn check_line(c: &Check, you: &You) -> Html {
    let a = usable(c.act.as_ref(), you);
    html! {
        div.row.done[c.done()] data-role=(role::RT_CHECK) data-key=(c.key) data-cell=(c.cell) {
            span.tm {}
            span.ki {
                @if let Some(a) = a {
                    form.act method="post" action=(a.path) {
                        (hidden(a))
                        button.ck type="submit" data-role=(role::ACTION) data-action=(a.action.name) aria-pressed=(c.done()) {
                            span.off { (icon(Icon::Task, Size::Row)) }
                            span.on { (icon(Icon::TaskDone, Size::Row)) }
                            span.vh { (a.label()) ": " (c.label) }
                        }
                    }
                } @else if c.done() {
                    (icon(Icon::TaskDone, Size::Row))
                } @else {
                    (icon(Icon::Task, Size::Row))
                }
            }
            span.tx {
                span.t { (c.label) }
                @if c.cell == "free" { span.m { span { (words::RT_FREE) } } }
            }
        }
    }
}

/// 루틴 한 줄. 누르면 아래에 이름과 요일 고치기(쉬는 루틴은 이름만), 쉬기나 다시 하기가 펼쳐진다. 쓸 수 없으면 글줄이다.
fn routine_line(r: &Routine, you: &You) -> Html {
    let set = usable(r.set.as_ref(), you);
    let turn = usable(r.turn.as_ref(), you);
    html! {
        div data-role=(role::RT_ROW) data-key=(r.key) data-state=(if r.paused { "paused" } else { "active" }) {
            @if set.is_some() || turn.is_some() {
                (fold_line(&r.key, "routine", &r.label, &r.meta(), html! {
                    @if let Some(a) = set {
                        form.edit method="post" action=(a.path) data-role=(role::RT_SET) {
                            (hidden(a))
                            (field(words::RT_NAME, "name", &r.label, NAME_MAX, None, true))
                            @if !r.paused { (day_picks("days", &r.days)) }
                            div.acts { (submit(a, Icon::Accept)) }
                        }
                    }
                    @if let Some(a) = turn { div.acts { (act_button(a)) } }
                }))
            } @else {
                p.tagl { b { (r.label) } (ms::meta(&r.meta())) }
            }
        }
    }
}

pub fn view(v: &RoutinesView, you: &You) -> Html {
    html! {
        div.notes.rtn data-role=(role::ROUTINES) {
            section.sec aria-labelledby="h-rt-today" {
                h2 id="h-rt-today" { (words::RT_TODAY) small { (v.checks.iter().filter(|c| c.done()).count()) "/" (v.checks.len()) } }
                @if v.checks.is_empty() { p.empty { (words::RT_TODAY_EMPTY) } }
                div.rows.nt data-role=(role::RT_TODAY) { @for c in &v.checks { (check_line(c, you)) } }
            }
            section.sec aria-labelledby="h-rt-all" {
                h2 id="h-rt-all" { (words::RT_ALL) small { (v.rows.len()) } }
                @if v.rows.is_empty() { p.empty { (words::RT_EMPTY) } }
                div.frows { @for r in &v.rows { (routine_line(r, you)) } }
            }
            // 새 루틴은 목록 아래 제 칸(옛 화면과 같은 자리). 접는 묶음 안에서는 360 폭에 요일 일곱 칸이 한 줄로 들지 않는다
            @if let Some(a) = usable(v.add.as_ref(), you) {
                section.sec aria-labelledby="h-rt-new" {
                    h2 id="h-rt-new" { (words::RT_NEW) }
                    form.edit method="post" action=(a.path) data-role=(role::RT_NEW) {
                        (hidden(a))
                        (field(words::RT_NAME, "name", "", NAME_MAX, None, true))
                        (day_picks("days", &[]))
                        div.acts { (submit(a, Icon::Add)) }
                    }
                }
            }
        }
    }
}
