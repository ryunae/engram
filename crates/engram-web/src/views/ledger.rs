//! 회계 화면 읽기(모듈 `ledger`). 첫 묶음(2026-12-28)은 받은 내역(`/ledger/inbox`)과 월 마감(`/ledger/close`), 둘째 묶음
//! (같은 날)은 검토(`/ledger/review`), 거래 하나(`/ledger/txn/<번호>`), 잔액(`/ledger/balances`)이다. `/ledger` 는 받은 내역으로
//! 보낸다. 쓰기(확정, 제외, 연결, 검토, 고치기, 영수증, 잔액 맞추기, 마감)는 동작 표가 단다(`ledger_write`).
//!
//! 누가 보는가: 옛 화면과 같이 주인 쪽만 본다. 사람 기기와 이 맥 안 문(보기만)은 주인 토큰으로 읽고, 확인하지 못한 기기는
//! 승인받으라는 거절 페이지(`device_read_only`), 봇은 `human_only` 다(봇 토큰을 API 에 넘기지도 않는다. API 도 장부 읽기는
//! ledger 범위 토큰만 받는다). 설정에서 회계 모듈이 꺼져 있으면 없는 주소이고 메뉴 칸도 없다.
//!
//! API: 받은 내역은 `GET /ledger/inbox`, `/ledger/accounts`, `/ledger/entities` 를 함께 부른다. 마감은 `GET /ledger/periods`,
//! `/ledger/integrity` 로 달을 고른 뒤 `GET /ledger/lock-check`, `/ledger/txns?state=posted&limit=1` 을 부르고, 영수증 없는
//! 사업 비용이 있으면 그 달 확정 거래(`limit=1000`)와 `/ledger/entities` 로 어느 거래인지 다시 센다(DB 함수와 같은 조건).
//! 검토는 `GET /ledger/txns?waiting=1&limit=1000`(초안과 검토 필요), `/ledger/review-groups`, `/ledger/rules`, 계정, 개인/사업을,
//! 거래 하나는 `GET /ledger/txn?id=`, 계정, 개인/사업을, 잔액은 `GET /ledger/balances` 를 부른다.
//!
//! 셋째 묶음(같은 날): 내역(`/ledger/txns?month=`)은 `GET /ledger/txns?month=&limit=1000`, `/ledger/pnl?from=&to=`(이 달),
//! 지난달 합계(이번 달이면 `/ledger/pnl/by?by=project` 로 지난달 같은 날까지, 아니면 `/ledger/pnl`), 계정, 개인/사업을 부른다.
//! 통계(`/ledger/report?year=&entity=`)는 `GET /ledger/pnl`, `/ledger/pnl/by?by=project`, `/ledger/vat?year=`, 개인/사업을,
//! 찾기(`/ledger/find?…`)는 거름이 있을 때 `GET /ledger/find?limit=200&…` 와 보관한 것까지의 계정(`?archived=1`)을 부른다.
//! 셋 다 옛 화면과 같은 API 이고 API, DB 함수, 마이그레이션은 바꾸지 않았다.

use std::collections::HashMap;

use engram_core::json::Value;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Chip, Doc, ModTab, Tab, Toast, You};
use crate::guard::Caller;
use crate::icons::Icon;
use crate::ledger::{
    self, Add, BalanceCard, Balances, Bunch, CatLine, Check, Choice, Close, Day, Edit, EditLine, Find, Found, FoundList, Group,
    HOLD_SUFFIX, InRow, Inbox, LedgerView, LineView, LinkLine, ListRow, MONTHS_SHOWN, MapLine, Month, MonthLine, Page, ProjLine, Receipt,
    Report, Review, RuleLine, Run, TYPES, Txn, TxnRow, VatLine, get, id, items, list, month_label, n, s, short_day, signed, truthy,
};
use crate::words;

pub const MODULE: &str = "ledger";
pub const ROOT: &str = "/ledger";
pub const INBOX: &str = "/ledger/inbox";
pub const CLOSE: &str = "/ledger/close";
pub const REVIEW: &str = "/ledger/review";
pub const BALANCES: &str = "/ledger/balances";
/// 셋째 묶음: 내역(`?month=`), 통계(`?year=&entity=`), 찾기(`?q=&from=&to=&account=&min=&max=&state=`).
pub const TXNS: &str = "/ledger/txns";
pub const REPORT: &str = "/ledger/report";
pub const FIND: &str = "/ledger/find";
/// 찾기 한도(옛 화면과 같다). 넘으면 앞의 것만 보인다.
const FIND_TOP: usize = 200;
/// 거래 하나(`/ledger/txn/<번호>`).
pub const TXN_PREFIX: &str = "/ledger/txn/";
/// 임시 저장 모두 확정과 묶음 고치기가 한 번에 보내는 수(API 한도).
pub const POST_TOP: usize = 500;
/// 고치기 양식의 빈 줄 수(줄을 더할 자리). 줄은 모두 [`EDIT_LINES`] 까지다.
const BLANK_LINES: usize = 2;
pub const EDIT_LINES: usize = 20;
/// 마감 화면에서 하나씩 보이는 영수증 없는 거래 수.
const RECEIPT_LINES: usize = 20;

/// 확인 필요한 까닭(DB `inbox_pick` 의 wait) `(값, 묶음 이름, 안내)`. 이 차례로 보인다. 결제수단 모름(instrument)은
/// 위 「결제수단 연결」이 맡는다. 큰 금액의 안내는 상한 금액을 넣어 다시 짓는다([`words::lg_large_hint`]).
/// 확인 필요 묶음: (까닭, 이름, 풀이). 이름만으로 알 수 있는 묶음(분류 못 정함)은 풀이를 두지 않는다.
const WAITS: [(&str, &str, &str); 5] = [
    ("same", words::LG_WAIT_SAME, words::LG_WAIT_SAME_HINT),
    ("category", words::LG_WAIT_CATEGORY, ""),
    ("gateway", words::LG_WAIT_GATEWAY, words::LG_WAIT_GATEWAY_HINT),
    ("large", words::LG_WAIT_LARGE, words::LG_WAIT_LARGE_HINT),
    ("locked", words::LG_WAIT_LOCKED, words::LG_WAIT_LOCKED_HINT),
];

/// 새 화면에 아직 없는 회계 화면(옛 화면 주소). 검토와 잔액은 둘째 묶음, 내역과 손 입력, 통계, 찾기는 셋째 묶음, 계정(개인/사업,
/// 시작 세트)은 넷째 묶음(`crate::ledger_accounts`)에서 옮겨 지금은 없다. 다시 생기면 여기에 넣는다(맨 아래 링크 줄).
const OLD_SCREENS: [(&str, &str); 0] = [];

/// 주소로 받는 알림 코드(동작이 끝나거나 거절되면 이 화면들로 돌아온다).
pub const DID_CODES: &[&str] = &[
    "ledger_accepted",
    "ledger_rule",
    "ledger_auto",
    "ledger_same",
    "ledger_skipped",
    "ledger_undone",
    "ledger_instrument",
    "ledger_map",
    "ledger_locked",
    "ledger_unlocked",
    "ledger_posted",
    "ledger_discarded",
    "ledger_reviewed",
    "ledger_marked",
    "ledger_unverified",
    "ledger_reclassed",
    "ledger_reclass_rule",
    "ledger_confirmed",
    "ledger_rule_dropped",
    "ledger_redone",
    "ledger_voided",
    "ledger_receipt",
    "ledger_receipt_dropped",
    "ledger_opened",
    "ledger_balance_same",
    "ledger_added",
    "ledger_drafted",
    "ledger_account_added",
    "ledger_account_saved",
    "ledger_account_kept",
    "ledger_account_back",
    "ledger_entity_added",
    "ledger_started_set",
    "ledger_post_held",
];
pub const SAY_CODES: &[&str] = &[
    "ledger_need_category",
    "ledger_need_account",
    "ledger_need_pattern",
    "ledger_need_reason",
    "ledger_auto_changed",
    "ledger_not_waiting",
    "ledger_unknown_instrument",
    "ledger_period_locked",
    "ledger_lock_blocked",
    "ledger_already_locked",
    "ledger_not_locked",
    "ledger_run_changed",
    "ledger_already_matched",
    "ledger_not_posted",
    "ledger_unknown_account",
    "ledger_unknown_entity",
    "ledger_gateway_rule",
    "ledger_invalid",
    "ledger_not_found",
    "ledger_no_token",
    "ledger_version_changed",
    "ledger_unbalanced",
    "ledger_need_lines",
    "ledger_line_account",
    "ledger_bad_amount",
    "ledger_bad_date",
    "ledger_held_account",
    "ledger_need_void_reason",
    "ledger_need_file",
    "ledger_big_file",
    "ledger_bad_file",
    "ledger_need_balance",
    "ledger_need_items",
    "ledger_txn_closed",
    "ledger_txn_posted",
    "ledger_not_draft",
    "ledger_not_simple",
    "ledger_not_migrated",
    "ledger_no_vat_account",
    "ledger_not_a_project",
    "ledger_same_account",
    "ledger_bad_vat",
    "ledger_bad_kind",
    "ledger_need_name",
    "ledger_bad_type",
    "ledger_account_taken",
    "ledger_account_in_use",
    "ledger_vat_taken",
    "ledger_entity_taken",
    "ledger_started",
    "not_owner",
    "bad_form",
    "ledger_busy",
    "form_busy",
    "api_down",
    "api_timeout",
    "api_refused",
    "api_broken",
];

/// 설정에서 회계 모듈이 켜져 있다(`[modules] enabled`, 칸이 없으면 켜짐).
pub fn on(web: &Web) -> bool {
    web.cfg.modules.iter().any(|m| m.name == MODULE && m.on)
}

/// 회계를 볼 수 있는 쪽(사람 기기, 이 맥 안 문). 옛 화면의 주인 기기와 같다.
pub fn owner_side(code: &str) -> bool {
    matches!(code, "human" | "local")
}

/// 메뉴의 회계 칸. 회계 모듈이 켜져 있고 주인 쪽이 볼 때만 있다(거절 페이지에는 없다).
pub fn menu_tab(web: &Web, you: &You) -> Option<ModTab> {
    (on(web) && owner_side(you.code)).then(|| ModTab {
        name: MODULE,
        title: words::LEDGER,
        icon: Icon::Wallet,
        href: INBOX.to_owned(),
        warn: false,
    })
}

/// 메뉴 칸: 안쪽 모듈(회계, 원고) 칸이 있으면 바깥 모듈 칸 앞에 둔다(엔그램 제 화면이 먼저, 칸이 많아 접힐 때 바깥 칸이 먼저 접힌다).
pub fn menu(web: &Web, you: &You, mods: &[ModTab]) -> Vec<ModTab> {
    menu_tab(web, you).into_iter().chain(crate::views::ms::menu_tab(web, you)).chain(mods.iter().cloned()).collect()
}

/// 회계를 열 수 없으면 그 거절 페이지.
pub(crate) fn refused(web: &Web, who: &Caller) -> Option<Doc> {
    if !on(web) {
        return Some(Doc::fail(404, "not_found", None));
    }
    let (status, code, text) = match who {
        Caller::Human { .. } | Caller::Local => return None,
        Caller::Device { .. } => (403, "device_read_only", words::LG_DEVICE),
        Caller::Bot { .. } => (403, "human_only", words::LG_BOT),
    };
    let mut d = Doc::fail(status, code, None);
    if let Some(f) = d.fail_mut() {
        f.text = text.to_owned();
    }
    Some(d)
}

/// API 가 장부 읽기를 거절했거나 닿지 않았다. 토큰 문제면 회계 글로 알린다.
pub(crate) fn api_failed(e: &ApiFail) -> Doc {
    let (status, code) = e.status();
    let mut d = Doc::fail(status, code, None);
    if matches!(e, ApiFail::Refused(401 | 403, _))
        && let Some(f) = d.fail_mut()
    {
        f.text = words::LG_NO_TOKEN.to_owned();
    }
    d
}

pub struct Ask<'a> {
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
    /// 알림에 넣는 수(한 번에 확정한 건수).
    pub n: Option<&'a str>,
    /// 한 번에 확정한 묶음(알림의 취소).
    pub run: Option<&'a str>,
    /// 마감 화면, 내역 화면의 달(`YYYY-MM`).
    pub month: Option<&'a str>,
    /// 셋째 묶음 화면의 주소 칸(통계의 해와 개인/사업, 찾기 칸, 방금 넣은 내역의 통장/카드와 개인/사업).
    pub look: Look<'a>,
}

/// 주소로 받는 보기 칸. 값은 그대로이고 읽는 쪽이 꼴을 본다.
#[derive(Clone, Copy, Debug, Default)]
pub struct Look<'a> {
    pub year: Option<&'a str>,
    pub entity: Option<&'a str>,
    pub q: Option<&'a str>,
    pub from: Option<&'a str>,
    pub to: Option<&'a str>,
    pub account: Option<&'a str>,
    pub min: Option<&'a str>,
    pub max: Option<&'a str>,
    pub state: Option<&'a str>,
    /// 내역 추가 뒤 돌아왔을 때 고른 통장/카드(`acc`)와 개인/사업(`ent`, 빈 값은 선택 안 함).
    pub acc: Option<&'a str>,
    pub ent: Option<&'a str>,
}

fn digits(v: &str) -> bool {
    !v.is_empty() && v.len() <= 18 && v.bytes().all(|b| b.is_ascii_digit())
}

fn toast(ask: &Ask<'_>) -> Option<Toast> {
    if let Some(code) = ask.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::lg_say(code).to_owned(), warn: true, undo: None });
    }
    let code = ask.did.and_then(|c| DID_CODES.iter().find(|x| **x == c))?;
    let count = ask.n.filter(|v| digits(v)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let month = ask.month.filter(|m| ledger::is_month(m)).map(month_label).unwrap_or_default();
    let undo = match *code {
        "ledger_auto" => ask.run.filter(|r| digits(r)).and_then(|r| Act::new(find("ledger_undo"), &[r], false)),
        _ => None,
    };
    // 확정이 끊겨 임시 저장으로 남은 것은 해낸 일이 아니라 경고다
    Some(Toast { code, text: words::lg_did(code, count, &month), warn: *code == "ledger_post_held", undo })
}

pub(crate) fn old_links(web: &Web) -> Vec<(&'static str, String)> {
    let Some(old) = web.cfg.old_url.as_deref() else { return Vec::new() };
    OLD_SCREENS.iter().map(|(t, p)| (*t, crate::views::old::href(old, p))).collect()
}

/// 회계 안의 화면 칩. 차례는 일하는 차례(받은 내역, 검토, 잔액, 마감) 다음 보는 화면(내역, 통계, 찾기), 맨 끝에 가끔 여는
/// 계정이고 수는 지금 화면 칩에만 붙인다.
pub(crate) fn nav(here: &str, count: Option<usize>) -> Vec<Chip> {
    [
        ("inbox", words::LG_INBOX, INBOX),
        ("review", words::LG_REVIEW, REVIEW),
        ("balances", words::LG_BALANCES, BALANCES),
        ("close", words::LG_CLOSE, CLOSE),
        ("txns", words::LG_TXNS, TXNS),
        ("report", words::LG_REPORT, REPORT),
        ("find", words::LG_FIND, FIND),
        ("accounts", words::LG_ACCOUNTS, crate::ledger_accounts::ACCOUNTS),
    ]
    .into_iter()
    .map(|(code, label, href)| Chip {
        code,
        label: label.to_owned(),
        count: count.filter(|_| href == here),
        href: href.to_owned(),
        here: href == here,
    })
    .collect()
}

/// 거래 하나의 주소.
pub fn txn_href(id: &str) -> String {
    format!("{TXN_PREFIX}{id}")
}

/// `/ledger/txn/<번호>` 의 번호(1~18자리 수).
pub fn txn_id(path: &str) -> Option<&str> {
    path.strip_prefix(TXN_PREFIX).filter(|x| digits(x) && !x.starts_with('0'))
}

pub(crate) fn page(who: &Caller, path: String, title: &'static str, view: LedgerView, ask: &Ask<'_>) -> Doc {
    let mut d = Doc::page(path, title, Tab::Module(MODULE), You::of(who));
    d.blocks.push(Block::Ledger(Box::new(view)));
    d.toast = toast(ask);
    d
}

// --- 받은 내역 ---

fn live(v: &Value) -> bool {
    !truthy(v, "archived")
}

/// 분류 고르기: 종류별, 이관 보류·부가세·보관 계정은 뺀다.
fn categories(accounts: &[Value]) -> Vec<Choice> {
    TYPES
        .iter()
        .map(|(t, label)| Choice {
            label,
            opts: accounts
                .iter()
                .filter(|a| s(a, "type") == *t && !s(a, "code").ends_with(HOLD_SUFFIX) && s(a, "vat").is_empty() && live(a))
                .map(|a| (s(a, "code").to_owned(), s(a, "name").to_owned()))
                .collect(),
        })
        .filter(|c| !c.opts.is_empty())
        .collect()
}

/// 통장·카드 고르기(결제수단 연결): 자산과 부채 가운데 부가세·보관 계정은 뺀다.
fn money(accounts: &[Value]) -> Vec<Choice> {
    TYPES
        .iter()
        .filter(|(t, _)| matches!(*t, "asset" | "liability"))
        .map(|(t, label)| Choice {
            label,
            opts: accounts
                .iter()
                .filter(|a| s(a, "type") == *t && s(a, "vat").is_empty() && live(a) && !s(a, "code").ends_with(HOLD_SUFFIX))
                .map(|a| (s(a, "code").to_owned(), s(a, "name").to_owned()))
                .collect(),
        })
        .filter(|c| !c.opts.is_empty())
        .collect()
}

/// 자동 판단의 까닭. 판단이 없는 옛 답이면 결제수단을 모를 때 연결부터, 아니면 사람이 본다(옛 화면과 같다).
fn wait_of(r: &Value) -> String {
    match get(r, "plan") {
        Some(p @ Value::Dict(_)) => s(p, "wait").to_owned(),
        _ if s(r, "account").is_empty() => "instrument".to_owned(),
        _ => "category".to_owned(),
    }
}

fn in_row(r: &Value, repeat: bool) -> InRow {
    let plan = get(r, "plan").filter(|v| matches!(v, Value::Dict(_)));
    let suggest = get(r, "suggest").filter(|v| matches!(v, Value::Dict(_)));
    let wait = plan.map_or("", |p| s(p, "wait")).to_owned();
    let (account, entity) = match (plan.map(|p| s(p, "account")).filter(|a| !a.is_empty()), suggest) {
        (Some(a), _) => (a, plan.map_or("", |p| s(p, "entity"))),
        (None, Some(g)) => (s(g, "account"), s(g, "entity")),
        (None, None) => ("", ""),
    };
    let same = match get(r, "same") {
        Some(Value::List(x)) => x.first().map(|v| match v {
            Value::Int(t) => t.clone(),
            _ => String::new(),
        }),
        _ => None,
    }
    .filter(|t| digits(t));
    let meta: Vec<String> = [s(r, "instrument"), ledger::hour_min(s(r, "time")), s(r, "kind"), s(r, "category_hint"), s(r, "memo")]
        .iter()
        .map(|x| x.trim())
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect();
    let cp = s(r, "counterparty").trim();
    let gateway = truthy(r, "gateway");
    let key = format!("{}-{}", id(r, "import_id"), id(r, "row_no"));
    let ok = ledger::row_key(&key).is_some();
    let locked = wait == "locked";
    let accept = (ok && !locked).then(|| Act::new(find("ledger_accept"), &[&key], same.is_none())).flatten();
    let same_act = match (&same, ok && !locked) {
        (Some(t), true) => Act::new(find("ledger_same"), &[&key], true).map(|a| a.with("txn", Some(t.clone()))),
        _ => None,
    };
    let skip = ok.then(|| Act::new(find("ledger_skip"), &[&key], false)).flatten();
    InRow {
        key,
        date: short_day(s(r, "date")),
        title: if cp.is_empty() { words::LG_NO_COUNTERPARTY.to_owned() } else { cp.to_owned() },
        meta,
        amount: n(r, "amount"),
        wait,
        account: account.to_owned(),
        entity: entity.to_owned(),
        save: repeat && !gateway && !cp.is_empty(),
        pattern: cp.to_owned(),
        same: same.map(|t| {
            let href = Some(txn_href(&t));
            (t, href)
        }),
        accept,
        same_act,
        skip,
    }
}

pub fn inbox_view(web: &Web, inbox: &Value, accounts: &Value, entities: &Value) -> Inbox {
    let rows = list(inbox, "rows");
    let accounts = items(accounts);
    let names: HashMap<&str, &str> = accounts.iter().map(|a| (s(a, "code"), s(a, "name"))).collect();
    let known: Vec<(&Value, String)> = rows.iter().map(|r| (r, wait_of(r))).filter(|(_, w)| w != "instrument").collect();
    let auto: Vec<&Value> = known.iter().filter(|(_, w)| w.is_empty()).map(|(r, _)| *r).collect();
    let check: Vec<(&Value, String)> = known.iter().filter(|(_, w)| !w.is_empty()).map(|(r, w)| (*r, w.clone())).collect();
    let unknown = list(inbox, "unknown");
    let auto_max = n(inbox, "auto_max");
    // 같은 거래처가 확인 필요에 둘 이상이면 「다음에도 같은 분류」를 켜 둔다
    let mut seen: HashMap<(String, &str), usize> = HashMap::new();
    for (r, _) in &check {
        *seen.entry((s(r, "counterparty").trim().to_owned(), s(r, "side"))).or_default() += 1;
    }
    let repeat = |r: &Value| seen.get(&(s(r, "counterparty").trim().to_owned(), s(r, "side"))).is_some_and(|c| *c > 1);
    let mut out = Inbox { waiting: usize::try_from(n(inbox, "waiting")).unwrap_or(0).max(rows.len()), ..Inbox::default() };
    // 요약은 「n건 확정」 단추가 넣을 것(수와 합계)만 단추 바로 옆에 둔다. 확인 필요, 결제수단 연결은 아래 갈래가 이미 보인다
    if !auto.is_empty() {
        let auto_total: i128 = auto.iter().map(|r| n(r, "amount")).sum();
        out.sum = vec![(words::LG_SUM_AUTO, words::lg_count(auto.len())), (words::LG_SUM_AUTO_TOTAL, signed(auto_total))];
    }
    out.auto_n = auto.len();
    if !auto.is_empty() {
        out.auto = Act::new(find("ledger_auto"), &[], true).map(|a| a.with("expect", Some(auto.len().to_string())));
    }
    out.links = unknown
        .iter()
        .map(|u| LinkLine {
            label: s(u, "label").to_owned(),
            count: usize::try_from(n(u, "count")).unwrap_or(0),
            act: Act::new(find("ledger_instrument"), &[], true).map(|a| a.with("label", Some(s(u, "label").to_owned()))),
        })
        .filter(|l| !l.label.is_empty())
        .collect();
    out.maps = list(inbox, "labels")
        .iter()
        .map(|l| MapLine {
            label: s(l, "label").to_owned(),
            side: s(l, "side").to_owned(),
            count: usize::try_from(n(l, "count")).unwrap_or(0),
            act: Act::new(find("ledger_map"), &[], true)
                .map(|a| a.with("label", Some(s(l, "label").to_owned())).with("side", Some(s(l, "side").to_owned()))),
        })
        .filter(|m| !m.label.is_empty() && matches!(m.side.as_str(), "in" | "out"))
        .collect();
    let bunch = |code: &str, title: String, hint: Option<String>, open: bool, mut these: Vec<&Value>, sort: bool| {
        if sort {
            these.sort_by(|a, b| s(a, "counterparty").trim().cmp(s(b, "counterparty").trim()).then(s(a, "date").cmp(s(b, "date"))));
        }
        Bunch {
            code: code.to_owned(),
            title,
            total: these.iter().map(|r| n(r, "amount")).sum(),
            hint,
            open,
            rows: these.iter().map(|r| in_row(r, sort && repeat(r))).collect(),
        }
    };
    for (w, title, hint) in WAITS {
        let these: Vec<&Value> = check.iter().filter(|(_, x)| x == w).map(|(r, _)| *r).collect();
        if these.is_empty() {
            continue;
        }
        let hint = if w == "large" && auto_max > 0 { words::lg_large_hint(&ledger::won(auto_max)) } else { hint.to_owned() };
        out.check.push(bunch(w, title.to_owned(), Some(hint).filter(|h| !h.is_empty()), true, these, true));
    }
    // 위 표에 없는 까닭(새 값)은 한 묶음으로 모은다
    let other: Vec<&Value> = check.iter().filter(|(_, x)| !WAITS.iter().any(|w| w.0 == x)).map(|(r, _)| *r).collect();
    if !other.is_empty() {
        out.check.push(bunch("other", words::LG_WAIT_OTHER.to_owned(), None, true, other, true));
    }
    // 자동 분류는 분류별로, 많은 묶음부터. 접어 둔다
    let mut order: Vec<&str> = Vec::new();
    let mut by: HashMap<&str, Vec<&Value>> = HashMap::new();
    for r in &auto {
        let acc = get(r, "plan").map_or("", |p| s(p, "account"));
        if !by.contains_key(acc) {
            order.push(acc);
        }
        by.entry(acc).or_default().push(r);
    }
    order.sort_by_key(|k| std::cmp::Reverse(by[k].len()));
    for k in order {
        let title = names.get(k).copied().filter(|x| !x.is_empty()).unwrap_or(k).to_owned();
        out.sorted.push(bunch(k, title, None, false, by.remove(k).unwrap_or_default(), false));
    }
    out.runs = list(inbox, "runs")
        .iter()
        .map(|u| {
            let rid = id(u, "run");
            let locked = truthy(u, "locked");
            Run {
                undo: (!locked && digits(&rid)).then(|| Act::new(find("ledger_undo"), &[&rid], false)).flatten(),
                id: rid,
                n: usize::try_from(n(u, "n")).unwrap_or(0),
                total: n(u, "total"),
                at: short_time(web, s(u, "at")),
                locked,
            }
        })
        .collect();
    out.cats = categories(accounts);
    out.money = money(accounts);
    out.ents = items(entities).iter().filter(|x| live(x)).map(|x| (s(x, "code").to_owned(), s(x, "name").to_owned())).collect();
    out
}

/// `12.27 13:20`(이 화면의 시간대). 읽지 못하면 받은 글 그대로.
fn short_time(web: &Web, at: &str) -> String {
    match at.parse::<jiff::Timestamp>() {
        Ok(t) => {
            let z = t.to_zoned_datetime(web.cfg.tz.clone());
            format!("{}.{:02} {}", z.month(), z.day(), words::hm(z.hour(), z.minute()))
        }
        Err(_) => at.to_owned(),
    }
}

pub async fn inbox(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web, who) {
        return d;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (got, accounts, entities) = tokio::join!(
        web.api.get(b.clone(), "/ledger/inbox".to_owned()),
        web.api.get(b.clone(), "/ledger/accounts".to_owned()),
        web.api.get(b, "/ledger/entities".to_owned()),
    );
    let (got, accounts, entities) = match (got, accounts, entities) {
        (Ok(g), Ok(a), Ok(e)) => (g, a, e),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return api_failed(&e),
    };
    let i = inbox_view(web, &got, &accounts, &entities);
    let view = LedgerView { nav: nav(INBOX, Some(i.waiting)), old: old_links(web), page: Page::Inbox(Box::new(i)) };
    page(who, INBOX.to_owned(), words::LG_INBOX_TITLE, view, ask)
}

// --- 마감 ---

/// 고른 달이 없으면 이번 달 전까지 아직 열린 가장 옛 달(다음에 마감할 달), 없으면 이번 달(옛 화면과 같다).
pub fn pick_month(periods: &Value, asked: Option<&str>, this_month: &str) -> String {
    if let Some(m) = asked.filter(|m| ledger::is_month(m)) {
        return m.to_owned();
    }
    items(periods)
        .iter()
        .rev()
        .filter(|p| s(p, "status") != "locked")
        .map(|p| s(p, "month"))
        .find(|m| ledger::is_month(m) && *m < this_month)
        .unwrap_or(this_month)
        .to_owned()
}

fn state_of(count: usize, ok: &'static str) -> String {
    if count == 0 { ok.to_owned() } else { words::lg_to_fix(count) }
}

/// 영수증 없는 사업 비용 거래(DB `lock_check` 와 같은 조건: 확정, 비용 계정 줄, 사업 주체, 영수증 없음).
pub fn missing_receipts<'a>(txns: &'a Value, entities: &Value) -> Vec<&'a Value> {
    let business: Vec<&str> = items(entities).iter().filter(|e| s(e, "kind") == "business").map(|e| s(e, "code")).collect();
    items(txns)
        .iter()
        .filter(|t| s(t, "state") == "posted" && list(t, "receipts").is_empty())
        .filter(|t| list(t, "lines").iter().any(|l| s(l, "type") == "expense" && business.contains(&s(l, "entity"))))
        .collect()
}

pub struct CloseData<'a> {
    pub month: String,
    pub periods: &'a Value,
    pub check: &'a Value,
    pub integrity: Option<&'a Value>,
    pub posted: bool,
    /// 영수증 없는 거래를 다시 센 것(그 달 확정 거래, 개인/사업). 못 읽었거나 부르지 않았으면 없다.
    pub receipts: Option<Vec<&'a Value>>,
}

pub fn close_view(c: &CloseData<'_>) -> Close {
    let month = c.month.clone();
    let label = month_label(&month);
    let ck = c.check;
    let locked = truthy(ck, "locked");
    let count = |k: &str| usize::try_from(n(ck, k)).unwrap_or(0);
    let mismatch = list(ck, "balance_mismatch");
    let review = Some((words::LG_FIX_REVIEW, REVIEW.to_owned()));
    let mut checks = vec![
        Check {
            code: "drafts",
            title: words::LG_CK_DRAFTS,
            count: count("drafts"),
            state: state_of(count("drafts"), words::LG_NONE),
            bad: count("drafts") > 0,
            hint: None,
            fix: review.clone().filter(|_| count("drafts") > 0),
            lines: Vec::new(),
            more: 0,
        },
        Check {
            code: "needs_review",
            title: words::LG_CK_REVIEW,
            count: count("needs_review"),
            state: state_of(count("needs_review"), words::LG_NONE),
            bad: count("needs_review") > 0,
            hint: None,
            fix: review.filter(|_| count("needs_review") > 0),
            lines: Vec::new(),
            more: 0,
        },
    ];
    let receipts = count("missing_receipts");
    let mut rc = Check {
        code: "missing_receipts",
        title: words::LG_CK_RECEIPTS,
        count: receipts,
        state: state_of(receipts, words::LG_NONE),
        bad: receipts > 0,
        hint: None,
        fix: None,
        lines: Vec::new(),
        more: 0,
    };
    if receipts > 0 {
        match &c.receipts {
            Some(found) => {
                rc.lines = found
                    .iter()
                    .take(RECEIPT_LINES)
                    .map(|t| {
                        let cp = s(t, "counterparty").trim();
                        let total: i128 = list(t, "lines").iter().filter(|l| s(l, "type") == "expense").map(|l| n(l, "amount")).sum();
                        let text = format!(
                            "{} | {} | {}",
                            short_day(s(t, "date")),
                            if cp.is_empty() { words::LG_NO_COUNTERPARTY } else { cp },
                            ledger::won(total)
                        );
                        (text, Some(txn_href(&id(t, "id"))))
                    })
                    .collect();
                rc.more = receipts.saturating_sub(rc.lines.len());
            }
            // 그 달 거래를 못 읽었으면 찾기에서 그 달을 본다
            None => {
                let last = format!("{month}-01").parse::<jiff::civil::Date>().map(|d| d.days_in_month()).unwrap_or(28);
                rc.fix = Some((words::LG_FIX_FIND, format!("{FIND}?from={month}-01&to={month}-{last:02}")));
            }
        }
    }
    checks.push(rc);
    checks.push(Check {
        code: "balance_mismatch",
        title: words::LG_CK_BALANCE,
        count: mismatch.len(),
        state: if mismatch.is_empty() { words::LG_MATCH.to_owned() } else { words::lg_mismatch(mismatch.len()) },
        bad: !mismatch.is_empty(),
        hint: None,
        fix: (!mismatch.is_empty()).then(|| (words::LG_FIX_BALANCES, BALANCES.to_owned())),
        lines: mismatch
            .iter()
            .map(|b| {
                let name = if s(b, "name").is_empty() { s(b, "account") } else { s(b, "name") };
                (words::lg_balance_line(name, s(b, "as_of"), &ledger::won(n(b, "balance")), &ledger::won(n(b, "ledger"))), None)
            })
            .collect(),
        more: 0,
    });
    let blocking: usize = checks.iter().map(|c| c.count).sum();
    let (auto, inbox_new) = (count("auto"), count("inbox_new"));
    let mut sum = vec![(words::LG_SUM_BLOCKING, if blocking == 0 { words::LG_NONE.to_owned() } else { words::lg_count(blocking) })];
    let mut notes = Vec::new();
    if auto > 0 {
        sum.push((words::LG_SUM_AUTO_POSTED, words::lg_count(auto)));
        notes.push(Check {
            code: "auto",
            title: words::LG_NOTE_AUTO,
            count: auto,
            state: words::lg_count(auto),
            bad: false,
            hint: Some(words::LG_NOTE_AUTO_HINT),
            fix: None,
            lines: Vec::new(),
            more: 0,
        });
    }
    if inbox_new > 0 {
        sum.push((words::LG_SUM_INBOX_LEFT, words::lg_count(inbox_new)));
        notes.push(Check {
            code: "inbox_new",
            title: words::LG_NOTE_INBOX,
            count: inbox_new,
            state: words::lg_left(inbox_new),
            bad: true,
            hint: Some(words::LG_NOTE_INBOX_HINT),
            fix: Some((words::LG_FIX_INBOX, INBOX.to_owned())),
            lines: Vec::new(),
            more: 0,
        });
    }
    let ok = truthy(ck, "ok");
    let (act, why) = if locked {
        (Act::new(find("ledger_unlock"), &[&month], false), None)
    } else if !ok {
        (None, Some(words::LG_WHY_BLOCKED))
    } else if !c.posted {
        (None, Some(words::LG_WHY_EMPTY))
    } else {
        (Act::new(find("ledger_lock"), &[&month], true), None)
    };
    let integrity = c.integrity.and_then(|v| match get(v, "ok") {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    });
    let mut chips: Vec<Chip> = items(c.periods)
        .iter()
        .filter(|p| ledger::is_month(s(p, "month")))
        .map(|p| {
            let m = s(p, "month");
            let is_locked = s(p, "status") == "locked";
            let changed = matches!(get(p, "intact"), Some(Value::Bool(false)));
            let (code, state) = match (is_locked, changed) {
                (true, true) => ("changed", words::LG_MONTH_CHANGED),
                (true, false) => ("locked", words::LG_MONTH_LOCKED),
                _ => ("open", words::LG_MONTH_OPEN),
            };
            Chip { code, label: format!("{} | {state}", month_label(m)), count: None, href: format!("{CLOSE}?month={m}"), here: m == month }
        })
        .collect();
    let older = if chips.len() > MONTHS_SHOWN { chips.split_off(MONTHS_SHOWN) } else { Vec::new() };
    Close { month, label, locked, ok, posted: c.posted, sum, checks, notes, act, why, integrity, months: chips, older }
}

pub async fn close(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web, who) {
        return d;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (periods, integrity) =
        tokio::join!(web.api.get(b.clone(), "/ledger/periods".to_owned()), web.api.get(b.clone(), "/ledger/integrity".to_owned()));
    let periods = match periods {
        Ok(p) => p,
        Err(e) => return api_failed(&e),
    };
    let this_month = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).strftime("%Y-%m").to_string();
    let month = pick_month(&periods, ask.month, &this_month);
    let (check, posted) = tokio::join!(
        web.api.get(b.clone(), format!("/ledger/lock-check?month={month}")),
        web.api.get(b.clone(), format!("/ledger/txns?month={month}&state=posted&limit=1")),
    );
    let (check, posted) = match (check, posted) {
        (Ok(c), Ok(p)) => (c, !items(&p).is_empty()),
        (Err(e), _) | (_, Err(e)) => return api_failed(&e),
    };
    // 영수증 없는 거래는 수만 오니 어느 거래인지 다시 센다. 못 읽으면 옛 화면 찾기로 잇는다
    let wide = if n(&check, "missing_receipts") > 0 {
        let (t, e) = tokio::join!(
            web.api.get(b.clone(), format!("/ledger/txns?month={month}&state=posted&limit=1000")),
            web.api.get(b, "/ledger/entities".to_owned()),
        );
        t.ok().zip(e.ok())
    } else {
        None
    };
    let receipts = wide.as_ref().map(|(t, e)| missing_receipts(t, e));
    let data = CloseData { month, periods: &periods, check: &check, integrity: integrity.as_ref().ok(), posted, receipts };
    let c = close_view(&data);
    // 알림의 달 이름은 고른 달이다(주소에 달이 없어도)
    let shown = c.month.clone();
    let ask = Ask { did: ask.did, say: ask.say, n: ask.n, run: ask.run, month: Some(ask.month.unwrap_or(&shown)), look: ask.look };
    let view = LedgerView { nav: nav(CLOSE, None), old: old_links(web), page: Page::Close(Box::new(c)) };
    page(who, CLOSE.to_owned(), words::LG_CLOSE_TITLE, view, &ask)
}

// --- 검토 ---

/// 줄 하나가 통장·카드(자산, 부채) 줄인가. 부가세 계정은 뺀다.
fn money_line(l: &Value) -> bool {
    matches!(s(l, "type"), "asset" | "liability") && s(l, "vat").is_empty()
}

/// 목록에 보이는 거래 금액: 통장·카드에서 본 돈(들어오면 +). 통장·카드 줄이 없거나 서로 옮긴 것이면 차변 합이다.
pub fn txn_amount(t: &Value) -> i128 {
    let lines = list(t, "lines");
    let money: i128 = lines.iter().filter(|l| money_line(l)).map(|l| n(l, "amount")).sum();
    if money != 0 { money } else { lines.iter().map(|l| n(l, "amount")).filter(|a| *a > 0).sum() }
}

/// 거래 이름: 거래처, 없으면 메모, 그것도 없으면 「거래 번호」.
fn txn_title(t: &Value) -> String {
    let cp = s(t, "counterparty").trim();
    let memo = s(t, "memo").trim();
    if !cp.is_empty() {
        cp.to_owned()
    } else if !memo.is_empty() {
        memo.to_owned()
    } else {
        words::lg_txn_name(&id(t, "id"))
    }
}

fn held(t: &Value) -> bool {
    list(t, "lines").iter().any(|l| s(l, "account").ends_with(HOLD_SUFFIX))
}

/// 펼친 칸 설명: 통장·카드가 아닌 줄의 분류와 개인/사업(없으면 모든 줄의 계정).
fn txn_note(t: &Value, ents: &HashMap<&str, &str>) -> Vec<String> {
    let lines = list(t, "lines");
    let side: Vec<&Value> = lines.iter().filter(|l| !money_line(l)).collect();
    let these: Vec<&Value> = if side.is_empty() { lines.iter().collect() } else { side };
    let mut out: Vec<String> = Vec::new();
    for l in these {
        let name = if s(l, "account_name").is_empty() { s(l, "account") } else { s(l, "account_name") };
        let mut one = name.to_owned();
        if let Some(e) = ents.get(s(l, "entity")).filter(|e| !e.is_empty()) {
            one.push_str(&format!(" | {e}"));
        }
        if !out.contains(&one) {
            out.push(one);
        }
    }
    out
}

/// 거래 한 줄의 동작: 임시 저장은 확정과 삭제, 검토 필요는 확인(시트에서 가져온 거래면 확인 못 함도). `back` 은 돌아갈 곳(`txn`).
fn row_acts(t: &Value, back: Option<&str>) -> Vec<Act> {
    let (tid, ver) = (id(t, "id"), id(t, "version"));
    if !digits(&tid) || !digits(&ver) {
        return Vec::new();
    }
    let with_back = |a: Act| a.with("back", back.map(str::to_owned));
    match (s(t, "state"), s(t, "review")) {
        ("draft", _) => [
            Act::new(find("ledger_post"), &[], true).map(|a| with_back(a.with("id", Some(tid.clone())))),
            Act::new(find("ledger_discard"), &[&tid], false).map(|a| with_back(a.with("v", Some(ver.clone())))),
        ]
        .into_iter()
        .flatten()
        .collect(),
        ("posted", "needs_review") => {
            let confirm = Act::new(find("ledger_review"), &[&tid], true)
                .map(|a| with_back(a.with("v", Some(ver.clone())).with("review", Some("confirmed".to_owned()))));
            let unv =
                (s(t, "source") == "migrate" && !held(t)).then(|| Act::new(find("ledger_review"), &[&tid], false)).flatten().map(|a| {
                    with_back(a.named(words::LG_ACT_UNVERIFIED).with("v", Some(ver.clone())).with("review", Some("unverified".to_owned())))
                });
            confirm.into_iter().chain(unv).collect()
        }
        _ => Vec::new(),
    }
}

fn txn_row(t: &Value, ents: &HashMap<&str, &str>) -> TxnRow {
    let tid = id(t, "id");
    let memo = s(t, "memo").trim();
    let title = txn_title(t);
    let meta: Vec<String> = [ledger::hour_min(s(t, "time")), if memo != title { memo } else { "" }]
        .iter()
        .filter(|x| !x.is_empty())
        .map(|x| (*x).to_owned())
        .collect();
    TxnRow {
        date: short_day(s(t, "date")),
        title,
        meta,
        amount: txn_amount(t),
        note: txn_note(t, ents),
        href: txn_href(&tid),
        acts: row_acts(t, None),
        id: tid,
    }
}

fn names(v: &Value) -> HashMap<&str, &str> {
    items(v).iter().map(|x| (s(x, "code"), s(x, "name"))).collect()
}

pub fn review_view(waiting: &Value, groups: &Value, rules: &Value, accounts: &Value, entities: &Value) -> Review {
    let rows = items(waiting);
    let ents = names(entities);
    let by_id: HashMap<String, &Value> = rows.iter().map(|t| (id(t, "id"), t)).collect();
    let mut grouped: Vec<String> = Vec::new();
    let mut out = Review::default();
    for (k, g) in items(groups).iter().enumerate() {
        let its: Vec<(String, String)> =
            list(g, "items").iter().map(|x| (id(x, "id"), id(x, "version"))).filter(|(i, v)| digits(i) && digits(v)).collect();
        grouped.extend(its.iter().map(|(i, _)| i.clone()));
        let found: Vec<&Value> = its.iter().filter_map(|(i, _)| by_id.get(i).copied()).collect();
        let rule = get(g, "rule").filter(|r| matches!(r, Value::Dict(_)));
        let cp = s(g, "counterparty").trim();
        let account = rule.map(|r| s(r, "account")).filter(|a| !a.is_empty()).unwrap_or(s(g, "account"));
        let entity = rule.map(|r| s(r, "entity")).filter(|e| !e.is_empty()).unwrap_or("=");
        let pattern = rule.map_or(cp, |r| s(r, "pattern"));
        let now: Vec<&str> = [s(g, "account_name"), s(g, "entity_name")].into_iter().filter(|x| !x.is_empty()).collect();
        let migrate = !found.is_empty() && found.len() == its.len() && found.iter().all(|t| s(t, "source") == "migrate");
        let fields: Vec<String> = its.iter().take(POST_TOP).map(|(i, v)| format!("{i}-{v}")).collect();
        let carry = |a: Act| fields.iter().fold(a, |a, f| a.with("it", Some(f.clone())));
        let side = s(g, "side").to_owned();
        out.groups.push(Group {
            code: format!("g{}", k + 1),
            title: if cp.is_empty() { words::LG_NO_COUNTERPARTY.to_owned() } else { cp.to_owned() },
            now: now.join(" | "),
            total: n(g, "total"),
            open: k == 0,
            items: fields.clone(),
            account: account.to_owned(),
            entity: entity.to_owned(),
            save: rule.is_some(),
            pattern: pattern.to_owned(),
            hint: rule.map(|r| words::lg_rule_hint(s(r, "pattern"))),
            rule: rule.is_some(),
            fix: (!fields.is_empty())
                .then(|| Act::new(find("ledger_reclass"), &[], true))
                .flatten()
                .map(|a| carry(a).with("side", Some(side.clone()))),
            ok: (!fields.is_empty()).then(|| Act::new(find("ledger_confirm"), &[], false)).flatten().map(carry),
            unv: (migrate && !fields.is_empty()).then(|| Act::new(find("ledger_unverified"), &[], false)).flatten().map(carry),
            // 묶음 머리가 이미 분류와 개인/사업을 보여서 줄마다 다시 쓰지 않는다
            rows: found.iter().map(|t| TxnRow { note: Vec::new(), ..txn_row(t, &ents) }).collect(),
            side,
        });
    }
    for t in rows {
        let r = txn_row(t, &ents);
        if s(t, "state") == "draft" {
            out.drafts.push(r);
        } else if held(t) {
            out.held.push(r);
        } else if !grouped.contains(&r.id) {
            out.singles.push(r);
        }
    }
    let in_groups: usize = out.groups.iter().map(|g| g.items.len()).sum();
    if !rows.is_empty() {
        out.sum.push((words::LG_SUM_WAITING, words::lg_count(rows.len())));
        for (k, c) in [
            (words::LG_SUM_DRAFTS, out.drafts.len()),
            (words::LG_SUM_GROUPS, in_groups),
            (words::LG_SUM_SINGLES, out.singles.len()),
            (words::LG_SUM_HELD, out.held.len()),
        ] {
            if c > 0 {
                out.sum.push((k, words::lg_count(c)));
            }
        }
    }
    if !out.drafts.is_empty() {
        out.post_all = Act::new(find("ledger_post"), &[], true)
            .map(|a| out.drafts.iter().take(POST_TOP).fold(a, |a, t| a.with("id", Some(t.id.clone()))));
    }
    out.rules = items(rules)
        .iter()
        .filter(|r| !s(r, "pattern").is_empty())
        .map(|r| {
            let what: Vec<&str> = [s(r, "account_name"), s(r, "entity_name")].into_iter().filter(|x| !x.is_empty()).collect();
            RuleLine {
                pattern: s(r, "pattern").to_owned(),
                side: s(r, "side").to_owned(),
                what: what.join(" | "),
                drop: Act::new(find("ledger_rule_drop"), &[], false)
                    .map(|a| a.with("pattern", Some(s(r, "pattern").to_owned())).with("side", Some(s(r, "side").to_owned()))),
            }
        })
        .collect();
    out.cats = categories(items(accounts));
    out.ents = items(entities).iter().filter(|x| live(x)).map(|x| (s(x, "code").to_owned(), s(x, "name").to_owned())).collect();
    out
}

pub async fn review(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web, who) {
        return d;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (waiting, groups, rules, accounts, entities) = tokio::join!(
        web.api.get(b.clone(), "/ledger/txns?waiting=1&limit=1000".to_owned()),
        web.api.get(b.clone(), "/ledger/review-groups".to_owned()),
        web.api.get(b.clone(), "/ledger/rules".to_owned()),
        web.api.get(b.clone(), "/ledger/accounts".to_owned()),
        web.api.get(b, "/ledger/entities".to_owned()),
    );
    let (waiting, groups, rules, accounts, entities) = match (waiting, groups, rules, accounts, entities) {
        (Ok(w), Ok(g), Ok(r), Ok(a), Ok(e)) => (w, g, r, a, e),
        (Err(e), ..) | (_, Err(e), ..) | (_, _, Err(e), ..) | (_, _, _, Err(e), _) | (.., Err(e)) => return api_failed(&e),
    };
    let r = review_view(&waiting, &groups, &rules, &accounts, &entities);
    let view = LedgerView { nav: nav(REVIEW, Some(items(&waiting).len())), old: old_links(web), page: Page::Review(Box::new(r)) };
    page(who, REVIEW.to_owned(), words::LG_REVIEW_TITLE, view, ask)
}

// --- 거래 하나 ---

/// 고치기 줄의 계정 고르기: 종류별, 이관 보류와 보관 계정은 뺀다(부가세 계정은 둔다).
fn line_accounts(accounts: &[Value]) -> Vec<Choice> {
    TYPES
        .iter()
        .map(|(t, label)| Choice {
            label,
            opts: accounts
                .iter()
                .filter(|a| s(a, "type") == *t && !s(a, "code").ends_with(HOLD_SUFFIX) && live(a))
                .map(|a| (s(a, "code").to_owned(), s(a, "name").to_owned()))
                .collect(),
        })
        .filter(|c| !c.opts.is_empty())
        .collect()
}

fn state_label(state: &str) -> &'static str {
    match state {
        "draft" => words::LG_ST_DRAFT,
        "void" => words::LG_ST_VOID,
        _ => words::LG_ST_POSTED,
    }
}

fn review_label(review: &str) -> &'static str {
    match review {
        "needs_review" => words::LG_RV_NEEDS,
        "unverified" => words::LG_RV_UNVERIFIED,
        _ => words::LG_RV_DONE,
    }
}

/// 받지 않은 고치기 양식의 칸에서 줄 칸들을 다시 읽는다(친 값 그대로). 빈 줄은 빼고 끝에 빈 줄을 다시 붙인다.
pub fn edit_lines_of(form: &[(String, String)]) -> Vec<EditLine> {
    let get = |k: String| form.iter().find(|(n, _)| *n == k).map(|(_, v)| v.trim().to_owned()).unwrap_or_default();
    (0..EDIT_LINES)
        .map(|i| EditLine {
            n: get(format!("l{i}.n")),
            account: get(format!("l{i}.account")),
            side: get(format!("l{i}.side")),
            amount: get(format!("l{i}.amount")),
            entity: get(format!("l{i}.entity")),
        })
        .filter(|l| !l.account.is_empty() || !l.amount.is_empty() || !l.n.is_empty())
        .chain(std::iter::repeat_n(EditLine::default(), BLANK_LINES))
        .take(EDIT_LINES)
        .collect()
}

pub fn txn_view(t: &Value, accounts: &Value, entities: &Value, again: Option<&[(String, String)]>) -> Txn {
    let tid = id(t, "id");
    let ver = id(t, "version");
    let state = s(t, "state").to_owned();
    let review = s(t, "review").to_owned();
    let ents = names(entities);
    let lines = list(t, "lines");
    let time = ledger::hour_min(s(t, "time"));
    let mut sum = vec![
        (words::LG_T_AMOUNT, signed(txn_amount(t))),
        (words::LG_T_DATE, if time.is_empty() { s(t, "date").to_owned() } else { format!("{} {time}", s(t, "date")) }),
    ];
    // 상태와 검토는 당연한 값(확정, 확인함)이면 쓰지 않고 임시 저장, 취소, 검토 필요, 확인 못 함일 때만 보인다
    if state != "posted" {
        sum.push((words::LG_T_STATE, state_label(&state).to_owned()));
    } else if review != "confirmed" {
        sum.push((words::LG_T_REVIEW, review_label(&review).to_owned()));
    }
    let title = txn_title(t);
    let cp = s(t, "counterparty").trim();
    let facts: Vec<(&'static str, String)> = [
        (words::LG_T_COUNTERPARTY, if cp == title { "" } else { cp }),
        (words::LG_T_MEMO, s(t, "memo").trim()),
        (words::LG_T_VOID_REASON, s(t, "void_reason").trim()),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(k, v)| (k, v.to_owned()))
    .collect();
    let adjusts = Some(id(t, "adjusts")).filter(|a| digits(a)).map(|a| {
        let h = txn_href(&a);
        (a, h)
    });
    let views: Vec<LineView> = lines
        .iter()
        .map(|l| LineView {
            n: id(l, "n"),
            account: s(l, "account").to_owned(),
            name: if s(l, "account_name").is_empty() { s(l, "account").to_owned() } else { s(l, "account_name").to_owned() },
            entity: ents.get(s(l, "entity")).map_or(s(l, "entity"), |e| *e).to_owned(),
            amount: n(l, "amount"),
            memo: s(l, "memo").trim().to_owned(),
        })
        .collect();
    let ok = digits(&tid) && digits(&ver);
    let acts = match state.as_str() {
        "draft" => row_acts(t, Some("txn")),
        "posted" if ok && review != "needs_review" => Act::new(find("ledger_review"), &[&tid], false)
            .map(|a| {
                a.named(words::LG_ACT_RECHECK)
                    .with("v", Some(ver.clone()))
                    .with("review", Some("needs_review".to_owned()))
                    .with("back", Some("txn".to_owned()))
            })
            .into_iter()
            .collect(),
        "posted" => row_acts(t, Some("txn")),
        _ => Vec::new(),
    };
    let live_ents: Vec<(String, String)> =
        items(entities).iter().filter(|x| live(x)).map(|x| (s(x, "code").to_owned(), s(x, "name").to_owned())).collect();
    let edit = (state == "posted" && ok).then(|| Act::new(find("ledger_redo"), &[&tid], true)).flatten().map(|a| {
        let field = |k: &str| again.and_then(|f| f.iter().find(|(n, _)| n == k)).map(|(_, v)| v.clone());
        let lines = match again {
            Some(f) => edit_lines_of(f),
            None => lines
                .iter()
                .map(|l| {
                    let x = n(l, "amount");
                    EditLine {
                        n: id(l, "n"),
                        account: s(l, "account").to_owned(),
                        side: if x < 0 { "credit" } else { "debit" }.to_owned(),
                        amount: x.unsigned_abs().to_string(),
                        entity: s(l, "entity").to_owned(),
                    }
                })
                .chain(std::iter::repeat_n(EditLine::default(), BLANK_LINES))
                .take(EDIT_LINES)
                .collect(),
        };
        Edit {
            act: a.with("v", Some(ver.clone())),
            date: field("date").unwrap_or_else(|| s(t, "date").to_owned()),
            counterparty: field("counterparty").unwrap_or_else(|| s(t, "counterparty").to_owned()),
            memo: field("memo").unwrap_or_else(|| s(t, "memo").to_owned()),
            reason: field("reason").unwrap_or_default(),
            lines,
            again: again.is_some(),
            accounts: line_accounts(items(accounts)),
            ents: live_ents.clone(),
        }
    });
    let void =
        (state == "posted" && ok).then(|| Act::new(find("ledger_void"), &[&tid], false)).flatten().map(|a| a.with("v", Some(ver.clone())));
    let open = state != "void" && digits(&tid);
    let receipts = list(t, "receipts")
        .iter()
        .map(|r| {
            let file = id(r, "file_id");
            Receipt {
                name: if s(r, "name").trim().is_empty() { words::LG_RECEIPTS.to_owned() } else { s(r, "name").trim().to_owned() },
                href: format!("{}{file}", crate::views::media::FILE_PREFIX),
                drop: (open && digits(&file)).then(|| Act::new(find("ledger_receipt_drop"), &[&tid, &file], false)).flatten(),
                file,
            }
        })
        .collect();
    Txn {
        title,
        sum,
        facts,
        adjusts,
        lines: views,
        acts,
        edit,
        void,
        receipts,
        upload: open.then(|| Act::new(find("ledger_receipt"), &[&tid], false)).flatten(),
        id: tid,
        state,
        review,
    }
}

/// 거래 하나. `again` 은 받지 않은 고치기 양식의 칸(친 값으로 양식을 다시 그린다).
pub async fn txn(web: &Web, who: &Caller, tid: &str, ask: &Ask<'_>, again: Option<&[(String, String)]>) -> Doc {
    if let Some(d) = refused(web, who) {
        return d;
    }
    if !digits(tid) || tid.starts_with('0') {
        return Doc::fail(404, "not_found", None);
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (got, accounts, entities) = tokio::join!(
        web.api.get(b.clone(), format!("/ledger/txn?id={tid}")),
        web.api.get(b.clone(), "/ledger/accounts".to_owned()),
        web.api.get(b, "/ledger/entities".to_owned()),
    );
    let (got, accounts, entities) = match (got, accounts, entities) {
        (Ok(g), Ok(a), Ok(e)) => (g, a, e),
        (Err(ApiFail::Refused(404, _)), _, _) => return Doc::fail(404, "not_found", None),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return api_failed(&e),
    };
    let mut t = txn_view(&got, &accounts, &entities, again);
    // 영수증 양식마다 새 열쇠: 두 번 눌러도 한 장만 붙인다(`once`)
    if let Some(u) = t.upload.as_mut() {
        u.fields.push(("key", crate::once::new_key()));
    }
    let view = LedgerView { nav: nav(TXN_PREFIX, None), old: old_links(web), page: Page::Txn(Box::new(t)) };
    page(who, txn_href(tid), words::LG_TXN_TITLE, view, ask)
}

// --- 잔액 ---

pub fn balances_view(list_: &Value, today: &str) -> Balances {
    let mut out = Balances { today: today.to_owned(), ..Balances::default() };
    let (mut off, mut unchecked) = (0, 0);
    for a in items(list_) {
        let code = s(a, "code");
        if code.is_empty() {
            continue;
        }
        let kind = s(a, "type").to_owned();
        let now = n(a, "now");
        let checked = get(a, "checked").filter(|c| matches!(c, Value::Dict(_)));
        let diff = checked.map_or(0, |c| n(c, "balance") - n(c, "ledger"));
        if checked.is_none() {
            unchecked += 1;
        } else if diff != 0 {
            off += 1;
        }
        out.cards.push(BalanceCard {
            code: code.to_owned(),
            name: if s(a, "name").is_empty() { code.to_owned() } else { s(a, "name").to_owned() },
            institution: s(a, "institution").trim().to_owned(),
            now,
            checked: checked.map(|c| {
                let state = if diff == 0 { words::LG_MATCH.to_owned() } else { words::lg_diff(&signed(diff)) };
                words::lg_checked(s(c, "as_of"), &ledger::won(n(c, "balance")), &state)
            }),
            off: diff != 0,
            warn: kind == "asset" && now < 0,
            act: Act::new(find("ledger_opening"), &[], true).map(|x| x.with("account", Some(code.to_owned()))),
            kind,
        });
    }
    // 통장, 카드 수는 목록이 이미 보여서 세지 않는다. 차이 있음과 대조 안 함만 있을 때 센다
    if off > 0 {
        out.sum.push((words::LG_SUM_OFF, words::lg_count(off)));
    }
    if unchecked > 0 {
        out.sum.push((words::LG_SUM_UNCHECKED, words::lg_count(unchecked)));
    }
    out
}

pub async fn balances(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web, who) {
        return d;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let got = match web.api.get(b, "/ledger/balances".to_owned()).await {
        Ok(v) => v,
        Err(e) => return api_failed(&e),
    };
    let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).strftime("%Y-%m-%d").to_string();
    let v = balances_view(&got, &today);
    let view = LedgerView { nav: nav(BALANCES, None), old: old_links(web), page: Page::Balances(Box::new(v)) };
    page(who, BALANCES.to_owned(), words::LG_BALANCES_TITLE, view, ask)
}

// --- 셋째 묶음: 내역, 손으로 넣기, 통계, 찾기 ---

/// `YYYY-MM` 에서 달을 더한다.
pub fn month_add(m: &str, k: i32) -> String {
    let y: i32 = m.get(..4).and_then(|y| y.parse().ok()).unwrap_or(2026);
    let mo: i32 = m.get(5..7).and_then(|x| x.parse().ok()).unwrap_or(1);
    let t = y * 12 + (mo - 1) + k;
    format!("{:04}-{:02}", t.div_euclid(12), t.rem_euclid(12) + 1)
}

fn line_name(l: &Value) -> String {
    if s(l, "account_name").is_empty() { s(l, "account").to_owned() } else { s(l, "account_name").to_owned() }
}

/// 거래를 가계부 한 줄로 본다(옛 화면과 같다). 부가세 줄은 빼고, 통장·카드 줄(자산, 부채)의 합이 오간 돈이고 나머지 줄이
/// 분류다. 분류 줄이 없고 통장·카드 줄이 둘 이상이면 이체다(옮긴 금액, 부호 없이). 통장·카드 줄이 없는 거래(이관 보류, 조정)는
/// 분류 쪽 합의 반대로 본다. `with_date` 면 앞 칸에 날짜를 둔다(찾기).
pub fn list_row(t: &Value, with_date: bool) -> ListRow {
    let lines = list(t, "lines");
    let plain: Vec<&Value> = lines.iter().filter(|l| s(l, "vat").is_empty()).collect();
    let (money, cats): (Vec<&Value>, Vec<&Value>) = plain.iter().partition(|l| matches!(s(l, "type"), "asset" | "liability"));
    let transfer = cats.is_empty() && money.len() >= 2;
    let mut what: Vec<String> = Vec::new();
    for l in &cats {
        let x = line_name(l);
        if !what.contains(&x) {
            what.push(x);
        }
    }
    let (amount, meta) = if transfer {
        let from = money.iter().find(|l| n(l, "amount") < 0).map(|l| line_name(l)).unwrap_or_default();
        let to = money.iter().find(|l| n(l, "amount") > 0).map(|l| line_name(l)).unwrap_or_default();
        (money.iter().map(|l| n(l, "amount")).filter(|a| *a > 0).sum(), vec![words::lg_move(&from, &to)])
    } else {
        let amount =
            if money.is_empty() { -cats.iter().map(|l| n(l, "amount")).sum::<i128>() } else { money.iter().map(|l| n(l, "amount")).sum() };
        let mut meta = what.clone();
        for l in &money {
            let x = line_name(l);
            if !meta.contains(&x) {
                meta.push(x);
            }
        }
        (amount, meta)
    };
    let tid = id(t, "id");
    let cp = s(t, "counterparty").trim();
    let memo = s(t, "memo").trim();
    let mut meta = meta;
    let title = if !cp.is_empty() {
        cp.to_owned()
    } else if !memo.is_empty() {
        memo.to_owned()
    } else if transfer {
        words::LG_MOVE.to_owned()
    } else if !what.is_empty() {
        // 분류 이름이 제목이 되면 둘째 줄에는 통장/카드만 남긴다(같은 말을 두 번 쓰지 않는다)
        meta.retain(|m| !what.contains(m));
        what.join(" | ")
    } else {
        words::lg_txn_name(&tid)
    };
    let (state, review) = (s(t, "state"), s(t, "review"));
    let void = state == "void";
    let mut flags: Vec<(&'static str, bool)> = Vec::new();
    if state == "draft" {
        flags.push((words::LG_ST_DRAFT, false));
    }
    if void {
        flags.push((words::LG_ST_VOID, false));
    }
    if held(t) {
        flags.push((words::LG_HELD, true));
    } else if review == "needs_review" && !void {
        flags.push((words::LG_RV_NEEDS, true));
    } else if review == "unverified" && !void {
        flags.push((words::LG_RV_UNVERIFIED, false));
    }
    ListRow { date: with_date.then(|| short_day(s(t, "date"))), title, meta, amount, transfer, void, flags, href: txn_href(&tid), id: tid }
}

/// 하루 머리(`12월 28일 월`). 날짜를 읽지 못하면 받은 글 그대로.
fn day_label(day: &str) -> String {
    match day.parse::<jiff::civil::Date>() {
        Ok(d) => words::lg_day(d.month(), d.day(), d.weekday()),
        Err(_) => day.to_owned(),
    }
}

/// 합계에 넣는 금액: 확정한 거래만(달 합계와 같이 임시 저장과 취소는 빼고), 이체도 뺀다.
fn counted(t: &Value, r: &ListRow) -> i128 {
    if r.transfer || s(t, "state") != "posted" { 0 } else { r.amount }
}

/// 이 달 내역을 하루씩 묶는다(받은 차례 그대로, 같은 날이 이어지면 한 묶음). 합계는 그날 오간 돈이다([`counted`]).
pub fn days_of(txns: &Value) -> Vec<Day> {
    let mut out: Vec<Day> = Vec::new();
    for t in items(txns) {
        let day = s(t, "date");
        let r = list_row(t, false);
        let add = counted(t, &r);
        match out.last_mut() {
            Some(d) if d.date == day => {
                d.total += add;
                d.rows.push(r);
            }
            _ => out.push(Day { date: day.to_owned(), label: day_label(day), total: add, rows: vec![r] }),
        }
    }
    out
}

/// 내역 추가의 분류 고르기: 지출, 수입, 이체(받는 통장·카드, 자본도). 이관 보류, 부가세, 보관 계정은 뺀다.
fn add_categories(accounts: &[Value]) -> Vec<Choice> {
    let pick = |types: &[&str]| -> Vec<(String, String)> {
        accounts
            .iter()
            .filter(|a| types.contains(&s(a, "type")) && !s(a, "code").ends_with(HOLD_SUFFIX) && s(a, "vat").is_empty() && live(a))
            .map(|a| (s(a, "code").to_owned(), s(a, "name").to_owned()))
            .collect()
    };
    [
        (words::LG_TYPE_EXPENSE, pick(&["expense"])),
        (words::LG_TYPE_INCOME, pick(&["income"])),
        (words::LG_GROUP_MOVE, pick(&["asset", "liability", "equity"])),
    ]
    .into_iter()
    .filter(|(_, o)| !o.is_empty())
    .map(|(label, opts)| Choice { label, opts })
    .collect()
}

/// 내역 화면에 쓰는 API 답.
pub struct MonthData<'a> {
    pub month: String,
    /// 오늘(`YYYY-MM-DD`, 이 화면의 시간대).
    pub today: String,
    pub txns: &'a Value,
    pub pnl: &'a Value,
    /// 견줄 지난달 합계(`total` 이 든 답). 못 읽었으면 없다.
    pub prev: Option<&'a Value>,
    pub accounts: &'a Value,
    pub entities: &'a Value,
}

/// 내역 추가 양식에 미리 넣을 값: 받지 않은 양식의 칸(친 값 그대로), 방금 넣고 돌아온 통장/카드와 개인/사업.
#[derive(Clone, Copy, Default)]
pub struct AddFrom<'a> {
    pub again: Option<&'a [(String, String)]>,
    pub acc: Option<&'a str>,
    pub ent: Option<&'a str>,
}

pub fn month_view(d: &MonthData<'_>, from: AddFrom<'_>) -> Month {
    let month = d.month.clone();
    let accounts = items(d.accounts);
    let this_month = d.today.get(..7) == Some(month.as_str());
    let days = days_of(d.txns);
    let total = get(d.pnl, "total").unwrap_or(&Value::Null);
    let (income, expense) = (n(total, "income"), n(total, "expense"));
    let shown = income != 0 || expense != 0 || !days.is_empty();
    let sum = if shown {
        vec![
            (words::LG_SUM_INCOME, ledger::won(income)),
            (words::LG_SUM_EXPENSE, ledger::won(expense)),
            (words::LG_SUM_NET, signed(income - expense)),
        ]
    } else {
        Vec::new()
    };
    let before = month_add(&month, -1);
    let versus = d.prev.and_then(|p| get(p, "total")).map(|t| (n(t, "income"), n(t, "expense"))).filter(|b| *b != (0, 0) && shown).map(
        |(pi, px)| {
            let base = words::lg_vs_base(before.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1), this_month);
            let parts: Vec<String> =
                [(words::LG_SUM_INCOME, income, pi), (words::LG_SUM_EXPENSE, expense, px), (words::LG_SUM_NET, income - expense, pi - px)]
                    .iter()
                    .map(|(name, now, was)| {
                        let diff = now - was;
                        words::lg_vs(name, &ledger::won(diff.abs()), (diff != 0).then_some(diff > 0))
                    })
                    .collect();
            words::lg_versus(&base, &parts)
        },
    );
    let money_list = money(accounts);
    let cats = add_categories(accounts);
    let ents: Vec<(String, String)> =
        items(d.entities).iter().filter(|x| live(x)).map(|x| (s(x, "code").to_owned(), s(x, "name").to_owned())).collect();
    let vat_on = accounts.iter().any(|a| matches!(s(a, "vat"), "input" | "output") && live(a));
    let add = (!money_list.is_empty() && !cats.is_empty()).then(|| Act::new(find("ledger_add"), &[], true)).flatten().map(|act| {
        let typed = |k: &str| from.again.and_then(|f| f.iter().find(|(n, _)| n == k)).map(|(_, v)| v.trim().to_owned());
        let first_ent = ents.first().map(|e| e.0.clone()).unwrap_or_default();
        Add {
            act,
            amount: typed("amount").unwrap_or_default(),
            date: typed("date").unwrap_or_else(|| d.today.clone()),
            account: typed("account").or(from.acc.map(str::to_owned)).unwrap_or_default(),
            category: typed("category").unwrap_or_default(),
            entity: typed("entity").or(from.ent.map(str::to_owned)).unwrap_or(first_ent),
            counterparty: typed("counterparty").unwrap_or_default(),
            memo: typed("memo").unwrap_or_default(),
            vat: typed("vat").unwrap_or_default(),
            vat10: typed("vat10").is_some_and(|v| matches!(v.as_str(), "1" | "on" | "true")),
            open: from.again.is_some() || from.acc.is_some(),
            money: money_list.clone(),
            cats,
            ents,
            vat_on,
        }
    });
    Month {
        label: month_label(&month),
        prev: (words::LG_PREV_MONTH.to_owned(), format!("{TXNS}?month={before}")),
        next: (words::LG_NEXT_MONTH.to_owned(), format!("{TXNS}?month={}", month_add(&month, 1))),
        month,
        sum,
        versus,
        days,
        add,
    }
}

/// 내역 화면. `again` 은 받지 않은 내역 추가 양식의 칸(친 값으로 양식을 다시 그린다).
pub async fn txns(web: &Web, who: &Caller, ask: &Ask<'_>, again: Option<&[(String, String)]>) -> Doc {
    if let Some(d) = refused(web, who) {
        return d;
    }
    let now = web.clock.now().to_zoned_datetime(web.cfg.tz.clone());
    let today = now.strftime("%Y-%m-%d").to_string();
    let this_month = today[..7].to_owned();
    let month = ask.month.filter(|m| ledger::is_month(m)).unwrap_or(&this_month).to_owned();
    let before = month_add(&month, -1);
    // 지난달 합계. 이번 달은 아직 다 안 지났으니 지난달도 같은 날까지만 센다(날짜로 묻는 pnl/by 의 total)
    let prev = if month == this_month {
        let last = format!("{before}-01").parse::<jiff::civil::Date>().map(|d| d.days_in_month()).unwrap_or(28);
        format!("/ledger/pnl/by?by=project&from={before}-01&to={before}-{:02}", now.day().min(last))
    } else {
        format!("/ledger/pnl?from={before}&to={before}")
    };
    let b = bearer(who, || web.cfg.owner_token());
    let (list_, pnl, prev, accounts, entities) = tokio::join!(
        web.api.get(b.clone(), format!("/ledger/txns?month={month}&limit=1000")),
        web.api.get(b.clone(), format!("/ledger/pnl?from={month}&to={month}")),
        web.api.get(b.clone(), prev),
        web.api.get(b.clone(), "/ledger/accounts".to_owned()),
        web.api.get(b, "/ledger/entities".to_owned()),
    );
    let (list_, pnl, accounts, entities) = match (list_, pnl, accounts, entities) {
        (Ok(t), Ok(p), Ok(a), Ok(e)) => (t, p, a, e),
        (Err(e), ..) | (_, Err(e), ..) | (_, _, Err(e), _) | (.., Err(e)) => return api_failed(&e),
    };
    let data = MonthData { month, today, txns: &list_, pnl: &pnl, prev: prev.as_ref().ok(), accounts: &accounts, entities: &entities };
    let from = AddFrom { again, acc: ask.look.acc, ent: ask.look.ent };
    let mut m = month_view(&data, from);
    // 양식마다 새 열쇠: 두 번 눌러도 한 번만 넣는다(`once`)
    if let Some(a) = m.add.as_mut() {
        a.act.fields.push(("key", crate::once::new_key()));
    }
    let view = LedgerView { nav: nav(TXNS, None), old: old_links(web), page: Page::Month(Box::new(m)) };
    page(who, TXNS.to_owned(), words::LG_TXNS_TITLE, view, ask)
}

/// 통계 화면에 쓰는 API 답.
pub struct ReportData<'a> {
    pub year: i32,
    /// 거른 개인/사업 코드(빈 값은 전체).
    pub entity: &'a str,
    pub pnl: &'a Value,
    pub by: &'a Value,
    pub vat: &'a Value,
    pub entities: &'a Value,
}

/// 분류별 한 쪽(지출이나 수입): 큰 것부터, 비중은 그 쪽 합에 견준 값이다(1% 아래는 「1% 미만」).
fn cat_lines(rows: &[(String, i128)]) -> Vec<CatLine> {
    let sum: i128 = rows.iter().map(|r| r.1).sum();
    rows.iter()
        .map(|(name, v)| CatLine {
            name: name.clone(),
            amount: *v,
            share: match (*v > 0 && sum > 0).then(|| v * 100 / sum) {
                Some(0) => words::LG_SHARE_SMALL.to_owned(),
                Some(p) => words::lg_share(p),
                None => String::new(),
            },
        })
        .collect()
}

pub fn report_view(d: &ReportData<'_>) -> Report {
    let year = d.year;
    let q = |y: i32| if d.entity.is_empty() { format!("{REPORT}?year={y}") } else { format!("{REPORT}?year={y}&entity={}", d.entity) };
    let mut ents = vec![Chip {
        code: "all",
        label: words::LG_REPORT_ALL.to_owned(),
        count: None,
        href: format!("{REPORT}?year={year}"),
        here: d.entity.is_empty(),
    }];
    ents.extend(items(d.entities).iter().filter(|x| !s(x, "code").is_empty()).map(|x| Chip {
        code: "entity",
        label: s(x, "name").to_owned(),
        count: None,
        href: format!("{REPORT}?year={year}&entity={}", s(x, "code")),
        here: s(x, "code") == d.entity,
    }));
    let total = get(d.pnl, "total").unwrap_or(&Value::Null);
    let t = [n(total, "income"), n(total, "expense"), n(total, "net")];
    let sum = if t[0] != 0 || t[1] != 0 {
        vec![(words::LG_SUM_INCOME, ledger::won(t[0])), (words::LG_SUM_EXPENSE, ledger::won(t[1])), (words::LG_SUM_NET, signed(t[2]))]
    } else {
        Vec::new()
    };
    let months: Vec<MonthLine> = list(d.pnl, "months")
        .iter()
        .filter_map(|m| {
            let month = s(m, "month");
            let k: u8 = month.get(5..7)?.parse().ok().filter(|k| (1..=12).contains(k))?;
            let (i, x) = (n(m, "income"), n(m, "expense"));
            // 해는 위 넘기기 줄에 있으니 달 이름만(좁은 폭의 표 첫 칸)
            (ledger::is_month(month) && (i != 0 || x != 0)).then(|| MonthLine {
                n: k,
                month: month.to_owned(),
                label: words::lg_month_name(k),
                href: format!("{TXNS}?month={month}"),
                income: i,
                expense: x,
            })
        })
        .collect();
    let mut cats: Vec<(&str, String, i128)> = list(d.pnl, "accounts")
        .iter()
        .map(|a| (s(a, "type"), if s(a, "name").is_empty() { s(a, "account").to_owned() } else { s(a, "name").to_owned() }, n(a, "total")))
        .filter(|x| x.2 != 0)
        .collect();
    cats.sort_by_key(|x| std::cmp::Reverse(x.2));
    let spent: Vec<(String, i128)> = cats.iter().filter(|x| x.0 == "expense").map(|x| (x.1.clone(), x.2)).collect();
    let earned: Vec<(String, i128)> = cats.iter().filter(|x| x.0 != "expense").map(|x| (x.1.clone(), x.2)).collect();
    // 프로젝트를 단 거래가 하나도 없으면(프로젝트 없음 한 줄뿐) 구역을 그리지 않는다
    let rows = list(d.by, "rows");
    let tagged = rows.iter().any(|r| !matches!(get(r, "key"), None | Some(Value::Null)));
    let projects = rows
        .iter()
        .filter(|_| tagged)
        .map(|r| ProjLine {
            name: match get(r, "name") {
                Some(Value::Str(x)) if !x.is_empty() => x.clone(),
                _ if matches!(get(r, "key"), None | Some(Value::Null)) => words::LG_NO_PROJECT.to_owned(),
                _ => words::LG_GONE_PROJECT.to_owned(),
            },
            income: n(r, "income"),
            expense: n(r, "expense"),
            net: n(r, "net"),
        })
        .collect();
    let vat = list(d.vat, "periods")
        .iter()
        .filter(|p| !s(p, "period").is_empty())
        .map(|p| VatLine {
            period: s(p, "period").to_owned(),
            label: words::lg_vat_period(s(p, "period")),
            half: s(p, "period").starts_with('H'),
            sales: n(p, "sales_supply"),
            output: n(p, "output_tax"),
            input: n(p, "input_tax"),
            net: n(p, "net"),
        })
        .collect();
    let vat_missing = matches!(get(d.vat, "vat_accounts").and_then(|v| get(v, "input")), None | Some(Value::Null));
    Report {
        year,
        label: words::lg_year(year),
        prev: (words::LG_PREV_YEAR.to_owned(), q(year - 1)),
        next: (words::LG_NEXT_YEAR.to_owned(), q(year + 1)),
        entity: d.entity.to_owned(),
        ents,
        sum,
        drafts: usize::try_from(n(d.pnl, "drafts")).unwrap_or(0),
        months,
        total: t,
        spent: cat_lines(&spent),
        earned: cat_lines(&earned),
        projects,
        vat,
        vat_missing,
    }
}

/// 개인/사업 코드 꼴(DB 와 같다: 영문 소문자, 숫자, 밑줄 1~32자).
fn entity_code(e: &str) -> bool {
    (1..=32).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub async fn report(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web, who) {
        return d;
    }
    let now = web.clock.now().to_zoned_datetime(web.cfg.tz.clone());
    let year = ask
        .look
        .year
        .filter(|y| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|y| y.parse::<i32>().ok())
        .filter(|y| (2000..=2099).contains(y))
        .unwrap_or(i32::from(now.year()));
    let entity = ask.look.entity.filter(|e| entity_code(e)).unwrap_or("");
    let q = if entity.is_empty() { String::new() } else { format!("&entity={entity}") };
    let b = bearer(who, || web.cfg.owner_token());
    let (pnl, by, vat, entities) = tokio::join!(
        web.api.get(b.clone(), format!("/ledger/pnl?from={year}-01&to={year}-12{q}")),
        web.api.get(b.clone(), format!("/ledger/pnl/by?by=project&from={year}-01-01&to={year}-12-31{q}")),
        web.api.get(b.clone(), format!("/ledger/vat?year={year}{q}")),
        web.api.get(b, "/ledger/entities".to_owned()),
    );
    let (pnl, by, vat, entities) = match (pnl, by, vat, entities) {
        (Ok(p), Ok(y), Ok(v), Ok(e)) => (p, y, v, e),
        (Err(e), ..) | (_, Err(e), ..) | (_, _, Err(e), _) | (.., Err(e)) => return api_failed(&e),
    };
    let r = report_view(&ReportData { year, entity, pnl: &pnl, by: &by, vat: &vat, entities: &entities });
    let view = LedgerView { nav: nav(REPORT, None), old: old_links(web), page: Page::Report(Box::new(r)) };
    page(who, REPORT.to_owned(), words::LG_REPORT_TITLE, view, ask)
}

/// 찾기 칸(주소 값, 앞뒤 빈칸을 빼고 너무 긴 글은 자른다. 꼴은 API 가 다시 본다).
pub fn find_of(look: &Look<'_>) -> Find {
    let one = |v: Option<&str>, top: usize| v.map(|x| x.trim().chars().take(top).collect::<String>()).unwrap_or_default();
    let mut f = Find {
        q: one(look.q, 100),
        from: one(look.from, 10),
        to: one(look.to, 10),
        account: one(look.account, 80),
        min: one(look.min, 20),
        max: one(look.max, 20),
        state: one(look.state, 10),
        ..Find::default()
    };
    f.more = [&f.from, &f.to, &f.account, &f.min, &f.max, &f.state].iter().any(|v| !v.is_empty());
    f
}

/// 찾기 칸으로 만든 API 주소. 빈 칸은 넣지 않는다.
pub fn find_api(f: &Find) -> String {
    let all =
        [("q", &f.q), ("from", &f.from), ("to", &f.to), ("account", &f.account), ("min", &f.min), ("max", &f.max), ("state", &f.state)];
    let pairs: Vec<(&str, &str)> = all.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (*k, v.as_str())).collect();
    format!("/ledger/find?limit={FIND_TOP}&{}", engram_core::py::urlencode(&pairs))
}

/// 찾기의 계정 고르기: 종류별, 보관한 계정도(이름 뒤에 보관), 이관 보류 계정은 뺀다.
fn find_accounts(accounts: &[Value]) -> Vec<Choice> {
    TYPES
        .iter()
        .map(|(t, label)| Choice {
            label,
            opts: accounts
                .iter()
                .filter(|a| s(a, "type") == *t && !s(a, "code").ends_with(HOLD_SUFFIX))
                .map(|a| (s(a, "code").to_owned(), if live(a) { s(a, "name").to_owned() } else { words::lg_archived(s(a, "name")) }))
                .collect(),
        })
        .filter(|c| !c.opts.is_empty())
        .collect()
}

/// 찾은 결과(`/ledger/find` 의 답 `{rows, more}`): 달마다 묶고 들어온 돈, 나간 돈을 센다([`counted`]).
pub fn found_of(got: &Value) -> FoundList {
    let rows = list(got, "rows");
    let (mut inflow, mut outflow) = (0i128, 0i128);
    let mut months: Vec<(String, Vec<ListRow>)> = Vec::new();
    let mut last = "";
    for t in rows {
        let r = list_row(t, true);
        let v = counted(t, &r);
        if v > 0 {
            inflow += v;
        } else {
            outflow += v;
        }
        let m = s(t, "date").get(..7).unwrap_or("");
        match months.last_mut() {
            Some((_, l)) if m == last => l.push(r),
            _ => months.push((month_label(m), vec![r])),
        }
        last = m;
    }
    let mut sum = vec![(words::LG_SUM_FOUND, words::lg_count(rows.len()))];
    if inflow != 0 {
        sum.push((words::LG_SUM_IN, signed(inflow)));
    }
    if outflow != 0 {
        sum.push((words::LG_SUM_OUT, signed(outflow)));
    }
    FoundList { count: rows.len(), cut: truthy(got, "more"), sum, months }
}

pub async fn find_page(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web, who) {
        return d;
    }
    let mut f = find_of(&ask.look);
    let b = bearer(who, || web.cfg.owner_token());
    let accounts = match web.api.get(b.clone(), "/ledger/accounts?archived=1".to_owned()).await {
        Ok(a) => a,
        Err(e) => return api_failed(&e),
    };
    f.accounts = find_accounts(items(&accounts));
    f.states = vec![Choice {
        label: "",
        opts: [("posted", words::LG_ST_POSTED), ("draft", words::LG_ST_DRAFT), ("void", words::LG_ST_VOID)]
            .iter()
            .map(|(v, t)| ((*v).to_owned(), (*t).to_owned()))
            .collect(),
    }];
    if f.any() {
        f.found = match web.api.get(b, find_api(&f)).await {
            Ok(v) => Found::Got(found_of(&v)),
            Err(ApiFail::Refused(400, _)) => Found::Bad,
            Err(e) => return api_failed(&e),
        };
    }
    let view = LedgerView { nav: nav(FIND, None), old: old_links(web), page: Page::Find(Box::new(f)) };
    page(who, FIND.to_owned(), words::LG_FIND_TITLE, view, ask)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(j: &str) -> Value {
        engram_core::json::loads(j).unwrap()
    }

    #[test]
    fn months_step_over_the_year() {
        assert_eq!(month_add("2026-12", 1), "2027-01");
        assert_eq!(month_add("2026-01", -1), "2025-12");
        assert_eq!(month_add("2026-03", -14), "2025-01");
    }

    #[test]
    fn report_hides_projects_when_none_is_tagged() {
        let empty = v("{}");
        let only_none = v(r#"{"rows": [{"key": null, "name": null, "income": 10, "expense": 5, "net": 5}]}"#);
        let d = ReportData { year: 2026, entity: "", pnl: &empty, by: &only_none, vat: &empty, entities: &v("[]") };
        assert!(report_view(&d).projects.is_empty());
        let tagged = v(r#"{"rows": [{"key": 3, "name": "새 단장", "income": 0, "expense": 5, "net": -5},
                                     {"key": null, "name": null, "income": 10, "expense": 0, "net": 10}]}"#);
        let d = ReportData { by: &tagged, ..d };
        let names: Vec<String> = report_view(&d).projects.into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["새 단장", words::LG_NO_PROJECT]);
    }

    #[test]
    fn found_counts_posted_money_only() {
        let card = |a: i64| format!(r#"{{"account": "LIA.CARD.A", "account_name": "카드", "type": "liability", "amount": {a}}}"#);
        let food = |a: i64| format!(r#"{{"account": "EXP.FOOD", "account_name": "식비", "type": "expense", "amount": {a}}}"#);
        let t = |id: i64, date: &str, state: &str, a: i64| {
            format!(r#"{{"id": {id}, "date": "{date}", "state": state_, "lines": [{}, {}]}}"#, card(-a), food(a))
                .replace("state_", &format!("\"{state}\""))
        };
        let got = v(&format!(
            r#"{{"rows": [{}, {}, {}, {}], "more": true}}"#,
            t(1, "2026-12-03", "posted", 1000),
            t(2, "2026-12-02", "draft", 500),
            t(3, "2026-11-30", "void", 700),
            t(4, "2026-11-02", "posted", 300)
        ));
        let f = found_of(&got);
        assert!(f.cut);
        assert_eq!(f.count, 4);
        let months: Vec<(&str, usize)> = f.months.iter().map(|(m, r)| (m.as_str(), r.len())).collect();
        assert_eq!(months, [("2026년 12월", 2), ("2026년 11월", 2)]);
        assert_eq!(f.sum.last().map(|x| x.1.as_str()), Some("-1,300"), "임시 저장과 취소는 세지 않는다");
    }

    #[test]
    fn find_address_skips_empty_fields_and_encodes() {
        let f = Find { q: "원두 상회".into(), from: "2026-12-01".into(), min: "1,000".into(), ..Find::default() };
        assert_eq!(find_api(&f), "/ledger/find?limit=200&q=%EC%9B%90%EB%91%90+%EC%83%81%ED%9A%8C&from=2026-12-01&min=1%2C000");
    }
}
