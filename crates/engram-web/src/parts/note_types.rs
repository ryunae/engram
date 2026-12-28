//! 노트 틀 화면(`/types`, 2026-12-29 옛 화면에서 옮김)의 HTML. 내용과 .md·.json, 쓰기는 `crate::note_types` 다.
//!
//! 새 부품을 만들지 않고 공용 부품을 쓴다: 위 머리(`ms::head`, 올라가는 길과 제목), 누르는 줄(`link_row`), 접는 묶음(`bunch`),
//! 누르면 아래로 펼치는 줄(`fold_line`), 입력 칸(`field`), 고르기 칸(`choice`), 켜고 끄는 칸(`check_box`), 본문 칸(`body_area`).

use super::*;
use crate::ledger::Choice;
use crate::note_types::{FORMATS, NAME_MAX, OPTIONS_TEXT_MAX, PATH, Prop, TypeOne, TypesList, TypesView};

fn submit(a: &Act, ic: Icon) -> Html {
    html! {
        button.b.p[a.primary] type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
            (icon(ic, Size::Row)) span { (a.label()) }
        }
    }
}

pub fn view(v: &TypesView, you: &You) -> Html {
    match v {
        TypesView::List(l) => list(l, you),
        TypesView::One(t) => one(t, you),
    }
}

fn list(l: &TypesList, you: &You) -> Html {
    html! {
        div.notes data-role=(role::TYPES) {
            section.sec aria-labelledby="h-types" {
                h2 id="h-types" { (words::TY_TITLE) small { (l.rows.len()) } }
                @if let Some(a) = usable(l.new.as_ref(), you) {
                    (bunch("type-new", words::TY_NEW, "", None, l.rows.is_empty(), html! {
                        form.edit method="post" action=(a.path) data-role=(role::TYPE_NEW) {
                            (hidden(a))
                            (field(words::TY_NAME, "name", "", NAME_MAX, None, true))
                            div.acts { (submit(a, Icon::Add)) }
                        }
                    }))
                }
                @if l.rows.is_empty() { p.empty { (words::TY_EMPTY) } }
                div.mlist {
                    @for r in &l.rows {
                        div data-role=(role::TYPE_ROW) data-name=(r.name) data-editable=(r.editable) {
                            (link_row(&r.href, html! { span.rt { span.t { (r.name) } (ms::meta(&r.meta())) } }))
                        }
                    }
                }
            }
        }
    }
}

/// 칸 한 줄. 고칠 수 있으면 누르면 아래에 보이는 이름 바꾸기와 선택지 추가가 펼쳐지고, 아니면 글줄이다.
fn prop_line(p: &Prop, you: &You) -> Html {
    let label = usable(p.label.as_ref(), you);
    let option = usable(p.option.as_ref(), you);
    html! {
        div data-role=(role::TYPE_PROP) data-name=(p.name) data-format=(p.format) {
            @if label.is_some() || option.is_some() {
                (fold_line(&p.name, "prop", &p.shown, &p.meta(), html! {
                    @if let Some(a) = label {
                        form.edit method="post" action=(a.path) data-role=(role::TYPE_LABEL) {
                            (hidden(a))
                            (field(words::TY_LABEL, "label", &p.shown, NAME_MAX, None, true))
                            div.acts { (submit(a, Icon::Accept)) }
                        }
                    }
                    @if let Some(a) = option {
                        form.edit method="post" action=(a.path) data-role=(role::TYPE_OPTION) {
                            (hidden(a))
                            (field(words::TY_OPTION, "option", "", NAME_MAX, None, true))
                            div.acts { (submit(a, Icon::Add)) }
                        }
                    }
                }))
            } @else {
                p.tagl { b { (p.shown) } (ms::meta(&p.meta())) }
            }
        }
    }
}

fn one(t: &TypeOne, you: &You) -> Html {
    let formats = [Choice { label: "", opts: FORMATS.iter().map(|(v, w)| ((*v).to_owned(), (*w).to_owned())).collect() }];
    html! {
        div.notes data-role=(role::TYPES) data-name=(t.name) data-editable=(t.editable) {
            (ms::head((words::TY_TITLE, PATH), &t.name, &t.meta(), false))
            section.sec data-role=(role::TYPE_PROPS) aria-labelledby="h-type-props" {
                h2 id="h-type-props" { (words::TY_PROPS) small { (t.props.len()) } }
                @if t.props.is_empty() { p.empty { (words::TY_PROPS_NONE) } }
                div.frows { @for p in &t.props { (prop_line(p, you)) } }
                @if !t.editable { p.hint { (words::TY_LOCKED) } }
            }
            @if t.add.is_some() || t.body_act.is_some() {
            section.sec aria-label=(words::TY_ADD) {
            @if let Some(a) = usable(t.add.as_ref(), you) {
                (bunch("type-add", words::TY_ADD, "", None, t.props.is_empty(), html! {
                    form.edit method="post" action=(a.path) data-role=(role::TYPE_ADD) {
                        (hidden(a))
                        div.two {
                            (field(words::TY_NAME, "name", "", NAME_MAX, None, true))
                            (choice(words::TY_FORMAT, "format", "", &formats, "text", true))
                        }
                        (field(words::TY_OPTIONS, "options", "", OPTIONS_TEXT_MAX, Some(words::TY_OPTIONS_HINT), false))
                        (check_box("required", words::TY_REQUIRED_PICK, false))
                        div.acts { (submit(a, Icon::Add)) }
                    }
                }))
            }
            @if let Some(a) = usable(t.body_act.as_ref(), you) {
                (bunch("type-body", words::TY_BODY, if t.body.is_empty() { "" } else { words::TY_BODY_SET }, None, false, html! {
                    form.edit method="post" action=(a.path) data-role=(role::TYPE_BODY) {
                        (hidden(a))
                        (body_area(&t.body, None))
                        p.hint { (words::TY_BODY_HINT) }
                        div.acts { (submit(a, Icon::Accept)) }
                    }
                }))
            }
            }
            }
        }
    }
}
