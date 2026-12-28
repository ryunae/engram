//! 회계 계정 화면(`/ledger/accounts`, 넷째 묶음 2026-12-29)의 HTML. 내용과 .md·.json 은 `crate::ledger_accounts` 다.
//!
//! 새 부품을 만들지 않고 공용 부품을 쓴다: 접는 묶음(`bunch`), 누르면 아래로 펼치는 줄(`fold_line`), 입력 칸(`field`),
//! 고르기 칸(`choice`), 이름과 값 줄(`facts`), 예외 배지는 쓰지 않는다(보류는 둘째 줄 글).

use super::*;
use crate::ledger::Choice;
use crate::ledger_accounts::{AccRow, Accounts, starter_names};

fn submit(a: &Act, ic: Icon) -> Html {
    html! {
        button.b.p[a.primary] type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
            (icon(ic, Size::Row)) span { (a.label()) }
        }
    }
}

/// 계정 한 줄: 누르면 아래에 고치기 칸과 보관(또는 보관 해제)이 펼쳐진다.
fn acc_line(r: &AccRow, kinds: &[Choice], you: &You) -> Html {
    let save = usable(r.save.as_ref(), you);
    let keep = usable(r.keep.as_ref(), you);
    let mut meta = r.meta();
    if r.held {
        meta.push(words::LG_SUM_HELD.to_owned());
    }
    html! {
        div data-role=(role::LEDGER_ACCOUNT) data-code=(r.code) data-off=(r.off) data-held=(r.held) {
            (fold_line(&r.code, "account", &r.name, &meta, html! {
                @if r.held { p.hint { (icon(Icon::Warn, Size::Small)) span { (words::LG_HELD_ACCOUNT) } } }
                @if let Some(a) = save {
                    form.edit method="post" action=(a.path) {
                        (hidden(a))
                        (field(words::LG_F_NAME, "name", &r.name, 80, None, true))
                        @if r.uses > 0 {
                            input type="hidden" name="type" value=(r.kind);
                        } @else {
                            (choice(words::LG_F_KIND, "type", "", kinds, &r.kind, true))
                        }
                        div.two {
                            (field(words::LG_F_INSTITUTION, "institution", &r.institution, 80, None, false))
                            (field(words::LG_F_HOLDER, "holder", &r.holder, 40, None, false))
                        }
                        @if r.uses > 0 { p.hint { (words::LG_KIND_FIXED) } }
                        div.acts { (submit(a, Icon::Accept)) }
                    }
                }
                @if let Some(k) = keep {
                    form.edit method="post" action=(k.path) {
                        (hidden(k))
                        @if !r.off { p.hint { (words::LG_KEEP_NOTE) } }
                        div.acts { (submit(k, if r.off { Icon::Revert } else { Icon::Later })) }
                    }
                }
            }))
        }
    }
}

pub fn page(a: &Accounts, you: &You) -> Html {
    let starter = usable(a.starter.as_ref(), you);
    let add = usable(a.add.as_ref(), you);
    let ent_add = usable(a.ent_add.as_ref(), you);
    html! {
        @if let Some(st) = starter {
            section.sec data-role=(role::SECTION) data-section=(role::SEC_LEDGER_STARTER) aria-label=(words::LG_STARTER) {
                h2 { (words::LG_STARTER) }
                p.hint { (words::lg_starter_note(&starter_names())) }
                form.edit method="post" action=(st.path) {
                    (hidden(st))
                    div.acts { (submit(st, Icon::Add)) }
                }
            }
        }
        @if let Some(ad) = add {
            section.sec data-role=(role::SECTION) data-section=(role::SEC_LEDGER_ACC_ADD) aria-label=(words::LG_ACCOUNT_ADD) {
                (bunch("account-add", words::LG_ACCOUNT_ADD, "", None, false, html! {
                    form.edit method="post" action=(ad.path) {
                        (hidden(ad))
                        div.two {
                            (field(words::LG_F_NAME, "name", "", 80, None, true))
                            (choice(words::LG_F_KIND, "type", words::LG_PICK, &a.kinds, "", true))
                        }
                        (field(words::LG_F_INSTITUTION, "institution", "", 80, None, false))
                        div.acts { (submit(ad, Icon::Add)) }
                    }
                }))
            }
        }
        // 위 칩이 이미 「계정」이라 제목을 다시 쓰지 않는다. 종류마다 접는 묶음(펼쳐 둠)
        section.sec data-role=(role::SECTION) data-section=(role::SEC_LEDGER_ACCOUNTS) aria-label=(words::LG_ACCOUNTS) {
            @if a.groups.is_empty() && starter.is_none() { p.empty { (words::LG_ACCOUNTS_EMPTY) } }
            @for g in &a.groups {
                (bunch(g.kind, g.title, &words::lg_items(g.rows.len()), None, true, html! {
                    @for r in &g.rows { (acc_line(r, &a.kinds, you)) }
                }))
            }
        }
        @if !a.kept.is_empty() {
            section.sec data-role=(role::SECTION) data-section=(role::SEC_LEDGER_KEPT) aria-label=(words::LG_KEPT) {
                (bunch("kept", words::LG_KEPT, &words::lg_items(a.kept.len()), None, false, html! {
                    @for r in &a.kept { (acc_line(r, &a.kinds, you)) }
                }))
            }
        }
        section.sec data-role=(role::SECTION) data-section=(role::SEC_LEDGER_ENTS) aria-label=(words::LG_ENTITIES) {
            (bunch("entities", words::LG_ENTITIES, &words::lg_items(a.ents.len()), None, true, html! {
                @if a.ents.is_empty() { p.empty { (words::LG_ENTITIES_EMPTY) } }
                @if !a.ents.is_empty() {
                    dl.facts data-role=(role::FACTS) {
                        @for e in &a.ents {
                            div data-role=(role::LEDGER_ENTITY) data-code=(e.code) { dt { (e.kind_name) } dd { (e.name) } }
                        }
                    }
                }
            }))
            @if let Some(ea) = ent_add {
                (bunch("entity-add", words::LG_ENTITY_ADD, "", None, false, html! {
                    form.edit method="post" action=(ea.path) {
                        (hidden(ea))
                        div.two {
                            (field(words::LG_F_NAME, "name", "", 40, None, true))
                            (choice(words::LG_F_KIND, "kind", "", &a.ent_kinds, "household", true))
                        }
                        div.acts { (submit(ea, Icon::Add)) }
                    }
                }))
            }
        }
    }
}
