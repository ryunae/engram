//! 모듈 장부(`/ledger`)의 경로표. 범위(ledger·owner)는 `token` 이 `module::Ledger` 로 본다.

use std::sync::Arc;

use super::{OK, route};
use crate::App;
use crate::fail::Q;
use crate::http::{Done, Job, Write};

pub fn posts(path: &str) -> Option<(Write, Done)> {
    match path {
        // 봇도(ledger 범위)
        "/ledger/draft" => route(|a, d| Box::pin(a.ledger_draft(d)), OK),
        "/ledger/draft/edit" => route(|a, d| Box::pin(a.ledger_draft_edit(d)), OK),
        "/ledger/draft/discard" => route(|a, d| Box::pin(a.ledger_draft_discard(d)), OK),
        "/ledger/receipt" => route(|a, d| Box::pin(a.ledger_receipt(d)), OK),
        // 받은 내역 넣기(ledger_inbox 범위 봇, 소유자)
        "/ledger/inbox" => route(|a, d| Box::pin(a.ledger_inbox_put(d)), OK),
        // 소유자만(owner 범위)
        "/ledger/post" => route(|a, d| Box::pin(a.ledger_post(d)), OK),
        "/ledger/void" => route(|a, d| Box::pin(a.ledger_void(d)), OK),
        "/ledger/review" => route(|a, d| Box::pin(a.ledger_review(d)), OK),
        "/ledger/receipt/drop" => route(|a, d| Box::pin(a.ledger_receipt_drop(d)), OK),
        "/ledger/account" => route(|a, d| Box::pin(a.ledger_account(d)), OK),
        "/ledger/entity" => route(|a, d| Box::pin(a.ledger_entity(d)), OK),
        "/ledger/balance" => route(|a, d| Box::pin(a.ledger_balance(d)), OK),
        "/ledger/lock" => route(|a, d| Box::pin(a.ledger_lock(d)), OK),
        "/ledger/unlock" => route(|a, d| Box::pin(a.ledger_unlock(d)), OK),
        "/ledger/migrate" => route(|a, d| Box::pin(a.ledger_migrate(d)), OK),
        "/ledger/redo" => route(|a, d| Box::pin(a.ledger_redo(d)), OK),
        "/ledger/opening" => route(|a, d| Box::pin(a.ledger_opening(d)), OK),
        "/ledger/reclass" => route(|a, d| Box::pin(a.ledger_reclass(d)), OK),
        "/ledger/rule" => route(|a, d| Box::pin(a.ledger_rule(d)), OK),
        "/ledger/inbox/accept" => route(|a, d| Box::pin(a.ledger_inbox_accept(d)), OK),
        "/ledger/inbox/skip" => route(|a, d| Box::pin(a.ledger_inbox_skip(d)), OK),
        "/ledger/instrument" => route(|a, d| Box::pin(a.ledger_instrument(d)), OK),
        "/ledger/inbox/auto" => route(|a, d| Box::pin(a.ledger_inbox_auto(d)), OK),
        "/ledger/inbox/undo" => route(|a, d| Box::pin(a.ledger_inbox_undo(d)), OK),
        "/ledger/category-map" => route(|a, d| Box::pin(a.ledger_category_map(d)), OK),
        _ => None,
    }
}

pub fn reads<'a>(a: &'a Arc<App>, path: &str, q: &'a Q) -> Option<Job<'a>> {
    Some(match path {
        "/ledger/txns" => Box::pin(a.ledger_txns(q)),
        "/ledger/txn" => Box::pin(a.ledger_txn(q)),
        "/ledger/find" => Box::pin(a.ledger_find(q)),
        "/ledger/accounts" => Box::pin(a.ledger_accounts(q)),
        "/ledger/entities" => Box::pin(a.ledger_entities(q)),
        "/ledger/periods" => Box::pin(a.ledger_periods(q)),
        "/ledger/lock-check" => Box::pin(a.ledger_lock_check(q)),
        "/ledger/trial" => Box::pin(a.ledger_trial(q)),
        "/ledger/pnl" => Box::pin(a.ledger_pnl(q)),
        "/ledger/pnl/by" => Box::pin(a.ledger_pnl_by(q)),
        "/ledger/vat" => Box::pin(a.ledger_vat(q)),
        "/ledger/integrity" => Box::pin(a.ledger_integrity(q)),
        "/ledger/balances" => Box::pin(a.ledger_balances(q)),
        "/ledger/review-groups" => Box::pin(a.ledger_review_groups(q)),
        "/ledger/rules" => Box::pin(a.ledger_rules(q)),
        "/ledger/inbox" => Box::pin(a.ledger_inbox(q)),
        _ => return None,
    })
}
