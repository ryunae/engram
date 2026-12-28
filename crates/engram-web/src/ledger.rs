//! 회계(모듈 `ledger`) 화면의 내용. 받은 내역(`/ledger/inbox`), 검토(`/ledger/review`), 거래 하나(`/ledger/txn/<번호>`),
//! 잔액(`/ledger/balances`), 월 마감(`/ledger/close`)이 같은 블록 [`LedgerView`] 하나로 그려진다(HTML 은 `parts::ledger`,
//! .md·.json 은 여기). 장부 값은 API 가 준 그대로 쓰고 화면은 거르기와 묶기만 한다. 금액은 원 단위 정수이고 통장·카드에서 본
//! 들어온 돈은 +, 나간 돈은 - 다. 거래 줄은 차변 +, 대변 - 다(DB 와 같다).
//!
//! 무엇이 마감을 막는지는 DB 함수 `ledger.lock_check` 가 정한다(초안, 검토 필요, 영수증 없는 사업 비용, 잔액 불일치).
//! 마감 화면은 그 넷을 그대로 보이고 줄마다 푸는 곳(검토, 거래, 잔액)으로 잇는다([`Check::fix`]).

use engram_core::json::Value;

use crate::doc::{Act, Chip};
use crate::role;
use crate::words;

/// 계정 코드 끝이 이것이면 이관 보류 계정이라 고르지 못한다(옛 화면과 같다).
pub const HOLD_SUFFIX: &str = ".MIGRATE.HOLD";
/// 고르기 칸의 계정 종류 차례와 이름.
pub const TYPES: [(&str, &str); 5] = [
    ("asset", words::LG_TYPE_ASSET),
    ("liability", words::LG_TYPE_LIABILITY),
    ("equity", words::LG_TYPE_EQUITY),
    ("income", words::LG_TYPE_INCOME),
    ("expense", words::LG_TYPE_EXPENSE),
];

#[derive(Clone, Debug)]
pub struct LedgerView {
    /// 회계 안의 화면 칩(받은 내역, 마감).
    pub nav: Vec<Chip>,
    /// 새 화면에 아직 없는 회계 화면(옛 화면 주소). 옛 화면 주소가 설정에 없으면 비었다.
    pub old: Vec<(&'static str, String)>,
    pub page: Page,
}

#[derive(Clone, Debug)]
pub enum Page {
    Inbox(Box<Inbox>),
    Close(Box<Close>),
    Review(Box<Review>),
    Txn(Box<Txn>),
    Balances(Box<Balances>),
}

impl Page {
    pub fn code(&self) -> &'static str {
        match self {
            Page::Inbox(_) => "inbox",
            Page::Close(_) => "close",
            Page::Review(_) => "review",
            Page::Txn(_) => "txn",
            Page::Balances(_) => "balances",
        }
    }
}

/// 검토 화면. 위에서 아래로: 요약, 임시 저장(확정, 삭제, 모두 확정), 가져오기 보류, 거래처별 분류(묶음마다 일괄 수정,
/// 모두 확인, 확인 못 함), 개별 확인, 자동 분류 규칙(삭제). 옛 화면 검토와 같은 차례다.
#[derive(Clone, Debug, Default)]
pub struct Review {
    pub sum: Vec<(&'static str, String)>,
    pub drafts: Vec<TxnRow>,
    /// 임시 저장 모두 확정(칸 `id` 여럿).
    pub post_all: Option<Act>,
    pub held: Vec<TxnRow>,
    pub groups: Vec<Group>,
    pub singles: Vec<TxnRow>,
    pub rules: Vec<RuleLine>,
    /// 묶음 고치기의 분류 고르기(종류별)와 개인/사업.
    pub cats: Vec<Choice>,
    pub ents: Vec<(String, String)>,
}

/// 거래 한 줄(검토 목록). 누르면 그 아래에 둘째 줄 설명, 동작 단추, 거래 보기 링크가 펼쳐진다.
#[derive(Clone, Debug)]
pub struct TxnRow {
    pub id: String,
    pub date: String,
    pub title: String,
    pub meta: Vec<String>,
    pub amount: i128,
    /// 펼친 칸의 설명(분류와 개인/사업 등).
    pub note: Vec<String>,
    pub href: String,
    /// 확정·삭제(임시 저장), 확인·확인 못 함(검토 필요). 단추마다 따로 양식이다.
    pub acts: Vec<Act>,
}

/// 거래처 묶음 하나(`ledger.review_groups`).
#[derive(Clone, Debug)]
pub struct Group {
    pub code: String,
    pub title: String,
    pub now: String,
    pub side: String,
    pub total: i128,
    pub open: bool,
    /// 묶음 거래 `<번호>-<판>`(칸 `it` 여럿).
    pub items: Vec<String>,
    /// 미리 고른 분류와 개인/사업(`=` 은 그대로). 규칙이 있으면 규칙 값이다.
    pub account: String,
    pub entity: String,
    pub save: bool,
    pub pattern: String,
    pub hint: Option<String>,
    pub rule: bool,
    /// 일괄 수정(`ledger_reclass`), 모두 확인(`ledger_confirm`), 확인 못 함(`ledger_unverified`, 모두 시트에서 가져온 거래일 때).
    pub fix: Option<Act>,
    pub ok: Option<Act>,
    pub unv: Option<Act>,
    pub rows: Vec<TxnRow>,
}

/// 자동 분류 규칙 하나.
#[derive(Clone, Debug)]
pub struct RuleLine {
    pub pattern: String,
    pub side: String,
    pub what: String,
    pub drop: Option<Act>,
}

/// 거래 하나 화면.
#[derive(Clone, Debug)]
pub struct Txn {
    pub id: String,
    pub title: String,
    pub state: String,
    pub review: String,
    pub sum: Vec<(&'static str, String)>,
    pub facts: Vec<(&'static str, String)>,
    /// 이 거래가 고친 원래 거래(번호, 주소).
    pub adjusts: Option<(String, String)>,
    pub lines: Vec<LineView>,
    /// 확정·삭제(임시 저장), 확인·검토 필요로 표시·확인 못 함(확정 거래).
    pub acts: Vec<Act>,
    pub edit: Option<Edit>,
    /// 거래 취소(칸 `reason` 꼭).
    pub void: Option<Act>,
    pub receipts: Vec<Receipt>,
    /// 영수증 붙이기(파일 하나, multipart).
    pub upload: Option<Act>,
}

/// 거래 줄 하나. `amount` 는 차변 +, 대변 - 다.
#[derive(Clone, Debug)]
pub struct LineView {
    pub n: String,
    pub account: String,
    pub name: String,
    pub entity: String,
    pub amount: i128,
    pub memo: String,
}

/// 거래 고치기 양식(`ledger_redo`, 칸 `v`). 값은 지금 거래이거나, 받지 않았을 때 친 값 그대로다.
#[derive(Clone, Debug)]
pub struct Edit {
    pub act: Act,
    pub date: String,
    pub counterparty: String,
    pub memo: String,
    pub reason: String,
    pub lines: Vec<EditLine>,
    /// 받지 않아 친 값으로 다시 그렸다(양식을 펼쳐 둔다).
    pub again: bool,
    /// 줄 계정 고르기(종류별, 이관 보류와 보관 계정은 뺀다)와 개인/사업.
    pub accounts: Vec<Choice>,
    pub ents: Vec<(String, String)>,
}

/// 고치기 양식의 줄 칸 하나(`l<i>.n`, `.account`, `.side`, `.amount`, `.entity`). `n` 은 원래 줄 번호(새 줄은 빈 값).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditLine {
    pub n: String,
    pub account: String,
    /// `debit`, `credit`.
    pub side: String,
    pub amount: String,
    pub entity: String,
}

/// 붙인 영수증 하나.
#[derive(Clone, Debug)]
pub struct Receipt {
    pub file: String,
    pub name: String,
    pub href: String,
    pub drop: Option<Act>,
}

/// 잔액 화면.
#[derive(Clone, Debug, Default)]
pub struct Balances {
    pub sum: Vec<(&'static str, String)>,
    pub cards: Vec<BalanceCard>,
    /// 잔액 맞추기의 날짜 칸 기본값(오늘).
    pub today: String,
}

/// 통장·카드 하나.
#[derive(Clone, Debug)]
pub struct BalanceCard {
    pub code: String,
    pub name: String,
    /// `asset`, `liability`.
    pub kind: String,
    pub institution: String,
    /// 오늘 장부 잔액(부채는 갚을 돈을 +).
    pub now: i128,
    /// 마지막 대조(날짜 | 실제 | 일치나 차이). 없으면 대조한 적 없음.
    pub checked: Option<String>,
    pub off: bool,
    /// 통장 잔액이 0 보다 적다.
    pub warn: bool,
    /// 잔액 맞추기(칸 `account`, `as_of`, `balance`).
    pub act: Option<Act>,
}

/// 고르기 칸의 한 묶음(종류 하나): (값, 보이는 이름).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub label: &'static str,
    pub opts: Vec<(String, String)>,
}

/// 받은 내역 화면. 위에서 아래로 읽는다: 요약 한 줄과 「N건 확정」, 결제수단 연결, 분류 짝짓기, 확인 필요(까닭별 묶음),
/// 자동 분류(분류별 묶음, 접힘), 최근 확정 묶음(마감 전까지 취소).
#[derive(Clone, Debug, Default)]
pub struct Inbox {
    /// 아직 정하지 않은 받은 줄 수(API `waiting`, 화면에 다 보이지 않을 수 있다).
    pub waiting: usize,
    /// 요약 칸 (이름, 값).
    pub sum: Vec<(&'static str, String)>,
    /// 자동 분류된 줄 수와 한 번에 확정하는 동작(칸 `expect`).
    pub auto_n: usize,
    pub auto: Option<Act>,
    pub links: Vec<LinkLine>,
    pub maps: Vec<MapLine>,
    pub check: Vec<Bunch>,
    pub sorted: Vec<Bunch>,
    pub runs: Vec<Run>,
    /// 분류 고르기(지출, 수입 등 종류별), 통장·카드 고르기, 개인/사업 고르기.
    pub cats: Vec<Choice>,
    pub money: Vec<Choice>,
    pub ents: Vec<(String, String)>,
}

/// 처음 보는 결제수단 하나: 통장·카드 계정을 골라 잇는다(동작 `ledger_instrument`, 칸 `label`).
#[derive(Clone, Debug)]
pub struct LinkLine {
    pub label: String,
    pub count: usize,
    pub act: Option<Act>,
}

/// 분류를 못 정한 줄의 명세서 분류 이름 하나: 장부 분류에 잇는다(동작 `ledger_map`, 칸 `label`, `side`).
#[derive(Clone, Debug)]
pub struct MapLine {
    pub label: String,
    /// `in`, `out`.
    pub side: String,
    pub count: usize,
    pub act: Option<Act>,
}

/// 접는 묶음 하나(확인 필요의 까닭, 자동 분류의 분류).
#[derive(Clone, Debug)]
pub struct Bunch {
    /// 까닭(`same`, `category` 등)이나 분류 계정 코드.
    pub code: String,
    pub title: String,
    pub total: i128,
    pub hint: Option<String>,
    pub open: bool,
    pub rows: Vec<InRow>,
}

/// 받은 줄 하나. 줄을 누르면 그 아래에 고르기와 동작이 펼쳐진다.
#[derive(Clone, Debug)]
pub struct InRow {
    /// `<가져오기 번호>-<줄 번호>`. 동작 주소의 `{row}` 다.
    pub key: String,
    pub date: String,
    pub title: String,
    pub meta: Vec<String>,
    pub amount: i128,
    /// 확인 필요한 까닭. 자동 분류면 비었다.
    pub wait: String,
    /// 미리 고른 분류와 개인/사업(자동 판단이나 거래처 규칙).
    pub account: String,
    pub entity: String,
    /// 「다음에도 같은 분류」를 켜 둔다(같은 거래처가 확인 필요에 둘 이상).
    pub save: bool,
    pub pattern: String,
    /// 장부에 같은 금액 거래가 있으면 그 번호와 옛 화면 주소.
    pub same: Option<(String, Option<String>)>,
    /// 확정(분류, 개인/사업, 규칙), 같은 거래, 제외. 마감한 달이면 제외만 있다.
    pub accept: Option<Act>,
    pub same_act: Option<Act>,
    pub skip: Option<Act>,
}

/// 최근 한 번에 확정한 묶음.
#[derive(Clone, Debug)]
pub struct Run {
    pub id: String,
    pub n: usize,
    pub total: i128,
    pub at: String,
    /// 마감한 달 거래가 있어 취소하지 못한다.
    pub locked: bool,
    pub undo: Option<Act>,
}

/// 월 마감 화면.
#[derive(Clone, Debug)]
pub struct Close {
    /// `2026-12`.
    pub month: String,
    pub label: String,
    pub locked: bool,
    /// 막는 것이 없다(DB `ok`).
    pub ok: bool,
    /// 이 달에 확정한 거래가 있다. 없으면 마감하지 않는다(빈 달을 잠그지 않게).
    pub posted: bool,
    pub sum: Vec<(&'static str, String)>,
    /// 막는 것 넷(늘 넷 다, 수가 0 이면 통과).
    pub checks: Vec<Check>,
    /// 막지 않고 알리기만 하는 것(수가 있을 때만).
    pub notes: Vec<Check>,
    /// 마감(열린 달, 막는 것이 없고 거래가 있을 때) 또는 마감 취소(잠긴 달, 칸 `reason`).
    pub act: Option<Act>,
    /// 마감을 누를 수 없는 까닭(열린 달).
    pub why: Option<&'static str>,
    /// 회계 검사(`ledger.integrity`). 읽지 못하면 없다.
    pub integrity: Option<bool>,
    /// 달 칩(새 달부터). 최근 [`MONTHS_SHOWN`] 달은 늘 보이고 나머지는 접는다.
    pub months: Vec<Chip>,
    pub older: Vec<Chip>,
}

/// 달 칩을 접지 않고 보이는 수.
pub const MONTHS_SHOWN: usize = 12;

/// 마감 검사 한 줄.
#[derive(Clone, Debug)]
pub struct Check {
    /// `drafts`, `needs_review`, `missing_receipts`, `balance_mismatch`, `auto`, `inbox_new`.
    pub code: &'static str,
    pub title: &'static str,
    pub count: usize,
    /// 수 옆에 보이는 상태 글(없음, 3건 정리 필요, 일치 등).
    pub state: String,
    pub bad: bool,
    pub hint: Option<&'static str>,
    /// 푸는 곳 (글자, 주소). 새 화면에 없으면 옛 화면 주소다.
    pub fix: Option<(&'static str, String)>,
    /// 하나씩 보이는 것(영수증 없는 거래, 잔액이 다른 계정): (글, 푸는 곳).
    pub lines: Vec<(String, Option<String>)>,
    /// 다 보이지 않은 수.
    pub more: usize,
}

/// 이 화면에 나온 동작 모두(.md 의 동작 표, 시험).
pub fn acts(v: &LedgerView) -> Vec<&Act> {
    let mut out: Vec<&Act> = Vec::new();
    match &v.page {
        Page::Inbox(i) => {
            out.extend(i.auto.iter());
            out.extend(i.links.iter().flat_map(|l| &l.act));
            out.extend(i.maps.iter().flat_map(|m| &m.act));
            for r in i.check.iter().chain(&i.sorted).flat_map(|b| &b.rows) {
                out.extend([&r.accept, &r.same_act, &r.skip].into_iter().flatten());
            }
            out.extend(i.runs.iter().flat_map(|r| &r.undo));
        }
        Page::Close(c) => out.extend(c.act.iter()),
        Page::Review(r) => {
            out.extend(r.post_all.iter());
            for t in r.drafts.iter().chain(&r.held).chain(&r.singles).chain(r.groups.iter().flat_map(|g| &g.rows)) {
                out.extend(t.acts.iter());
            }
            for g in &r.groups {
                out.extend([&g.fix, &g.ok, &g.unv].into_iter().flatten());
            }
            out.extend(r.rules.iter().flat_map(|l| &l.drop));
        }
        Page::Txn(t) => {
            out.extend(t.acts.iter());
            out.extend(t.edit.iter().map(|e| &e.act));
            out.extend(t.void.iter());
            out.extend(t.receipts.iter().flat_map(|r| &r.drop));
            out.extend(t.upload.iter());
        }
        Page::Balances(b) => out.extend(b.cards.iter().flat_map(|c| &c.act)),
    }
    out
}

// --- 값 읽기 ---

pub fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

pub fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    match get(v, k) {
        Some(Value::Str(x)) => x,
        _ => "",
    }
}

/// 정수 칸(없거나 다른 꼴이면 0).
pub fn n(v: &Value, k: &str) -> i128 {
    match get(v, k) {
        Some(Value::Int(x)) => x.parse().unwrap_or(0),
        Some(Value::Float(f)) if f.is_finite() => *f as i128,
        _ => 0,
    }
}

/// 수 칸의 글(정수면 그 글자, 아니면 빈 글).
pub fn id(v: &Value, k: &str) -> String {
    match get(v, k) {
        Some(Value::Int(x)) => x.clone(),
        Some(Value::Str(x)) if x.bytes().all(|b| b.is_ascii_digit()) => x.clone(),
        _ => String::new(),
    }
}

pub fn truthy(v: &Value, k: &str) -> bool {
    matches!(get(v, k), Some(Value::Bool(true)))
}

pub fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(x)) => x,
        _ => &[],
    }
}

pub fn items(v: &Value) -> &[Value] {
    match v {
        Value::List(x) => x,
        _ => &[],
    }
}

// --- 보이는 글 ---

/// 세 자리마다 쉼표를 찍은 원(부호는 음수만).
pub fn won(x: i128) -> String {
    let digits = x.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if x < 0 { format!("-{out}") } else { out }
}

/// 들어온 돈은 +, 나간 돈은 - 를 붙인 금액.
pub fn signed(x: i128) -> String {
    if x > 0 { format!("+{}", won(x)) } else { won(x) }
}

/// 금액 칸의 모양(`in`, `out`, `zero`). 색만으로 알리지 않고 부호를 함께 쓴다.
pub fn amount_class(x: i128) -> &'static str {
    match x {
        x if x > 0 => "in",
        x if x < 0 => "out",
        _ => "zero",
    }
}

/// `2026-12` 를 `2026년 12월` 로.
pub fn month_label(m: &str) -> String {
    match (m.get(..4), m.get(5..7)) {
        (Some(y), Some(mo)) if m.len() == 7 => format!("{y}년 {}월", mo.trim_start_matches('0')),
        _ => m.to_owned(),
    }
}

/// `2026-12-27` 을 `12.27` 로.
pub fn short_day(d: &str) -> String {
    match (d.get(5..7), d.get(8..10)) {
        (Some(m), Some(dd)) => format!("{}.{dd}", m.trim_start_matches('0')),
        _ => d.to_owned(),
    }
}

/// `13:20:00` 을 `13:20` 으로.
pub fn hour_min(t: &str) -> &str {
    let b = t.as_bytes();
    if b.len() == 8 && b[2] == b':' && b[5] == b':' { &t[..5] } else { t }
}

/// `YYYY-MM` 꼴인가(달 칸, 주소의 `{month}`).
pub fn is_month(m: &str) -> bool {
    let b = m.as_bytes();
    b.len() == 7
        && b[4] == b'-'
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[5..].iter().all(u8::is_ascii_digit)
        && matches!(m[5..].parse::<u8>(), Ok(1..=12))
}

/// 받은 줄 열쇠 `<가져오기>-<줄>` 를 두 수로. 둘 다 1~18자리 수여야 한다.
pub fn row_key(k: &str) -> Option<(&str, &str)> {
    let (a, b) = k.split_once('-')?;
    let ok = |x: &str| !x.is_empty() && x.len() <= 18 && x.bytes().all(|c| c.is_ascii_digit()) && !x.starts_with('0');
    (ok(a) && ok(b)).then_some((a, b))
}

// --- .json ---

use crate::doc::{act_value, chip_value, inline, opt_value};

fn pairs_json(p: &[(&'static str, String)]) -> Value {
    Value::List(p.iter().map(|(k, v)| Value::dict([("label", Value::str(*k)), ("value", Value::str(v))])).collect())
}

fn act_opt(a: Option<&Act>) -> Value {
    a.map_or(Value::Null, act_value)
}

fn choices_json(c: &[Choice]) -> Value {
    Value::List(
        c.iter()
            .map(|g| {
                Value::dict([
                    ("label", Value::str(g.label)),
                    (
                        "options",
                        Value::List(g.opts.iter().map(|(v, t)| Value::dict([("value", Value::str(v)), ("text", Value::str(t))])).collect()),
                    ),
                ])
            })
            .collect(),
    )
}

fn row_json(r: &InRow) -> Value {
    Value::dict([
        ("role", Value::str(role::FOLD_ROW)),
        ("id", Value::str(&r.key)),
        ("date", Value::str(&r.date)),
        ("title", Value::str(&r.title)),
        ("meta", Value::List(r.meta.iter().map(Value::str).collect())),
        ("amount", Value::int(r.amount)),
        ("wait", opt_value(Some(r.wait.as_str()).filter(|w| !w.is_empty()))),
        ("account", opt_value(Some(r.account.as_str()).filter(|a| !a.is_empty()))),
        ("entity", opt_value(Some(r.entity.as_str()).filter(|a| !a.is_empty()))),
        ("save", Value::Bool(r.save)),
        ("pattern", Value::str(&r.pattern)),
        ("same", r.same.as_ref().map_or(Value::Null, |(t, h)| Value::dict([("txn", Value::str(t)), ("href", opt_value(h.as_deref()))]))),
        ("actions", Value::List([&r.accept, &r.same_act, &r.skip].into_iter().flatten().map(act_value).collect())),
    ])
}

fn bunch_json(b: &Bunch) -> Value {
    Value::dict([
        ("role", Value::str(role::BUNCH)),
        ("code", Value::str(&b.code)),
        ("title", Value::str(&b.title)),
        ("count", Value::int(b.rows.len() as i128)),
        ("total", Value::int(b.total)),
        ("hint", opt_value(b.hint.as_deref())),
        ("rows", Value::List(b.rows.iter().map(row_json).collect())),
    ])
}

fn inbox_json(i: &Inbox) -> Value {
    Value::dict([
        ("waiting", Value::int(i.waiting as i128)),
        ("sum", pairs_json(&i.sum)),
        ("auto_count", Value::int(i.auto_n as i128)),
        ("auto", act_opt(i.auto.as_ref())),
        (
            "instruments",
            Value::List(
                i.links
                    .iter()
                    .map(|l| {
                        Value::dict([
                            ("label", Value::str(&l.label)),
                            ("count", Value::int(l.count as i128)),
                            ("action", act_opt(l.act.as_ref())),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "category_maps",
            Value::List(
                i.maps
                    .iter()
                    .map(|m| {
                        Value::dict([
                            ("label", Value::str(&m.label)),
                            ("side", Value::str(&m.side)),
                            ("count", Value::int(m.count as i128)),
                            ("action", act_opt(m.act.as_ref())),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("check", Value::List(i.check.iter().map(bunch_json).collect())),
        ("sorted", Value::List(i.sorted.iter().map(bunch_json).collect())),
        (
            "runs",
            Value::List(
                i.runs
                    .iter()
                    .map(|r| {
                        Value::dict([
                            ("run", Value::str(&r.id)),
                            ("count", Value::int(r.n as i128)),
                            ("total", Value::int(r.total)),
                            ("at", Value::str(&r.at)),
                            ("locked", Value::Bool(r.locked)),
                            ("action", act_opt(r.undo.as_ref())),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("categories", choices_json(&i.cats)),
        ("money_accounts", choices_json(&i.money)),
        ("entities", Value::List(i.ents.iter().map(|(v, t)| Value::dict([("value", Value::str(v)), ("text", Value::str(t))])).collect())),
    ])
}

fn check_json(c: &Check) -> Value {
    Value::dict([
        ("role", Value::str(role::LEDGER_CHECK)),
        ("code", Value::str(c.code)),
        ("title", Value::str(c.title)),
        ("count", Value::int(c.count as i128)),
        ("state", Value::str(&c.state)),
        ("bad", Value::Bool(c.bad)),
        ("hint", opt_value(c.hint)),
        ("fix", c.fix.as_ref().map_or(Value::Null, |(t, h)| Value::dict([("text", Value::str(*t)), ("href", Value::str(h))]))),
        (
            "lines",
            Value::List(c.lines.iter().map(|(t, h)| Value::dict([("text", Value::str(t)), ("href", opt_value(h.as_deref()))])).collect()),
        ),
        ("more", Value::int(c.more as i128)),
    ])
}

fn close_json(c: &Close) -> Value {
    Value::dict([
        ("month", Value::str(&c.month)),
        ("label", Value::str(&c.label)),
        ("locked", Value::Bool(c.locked)),
        ("ok", Value::Bool(c.ok)),
        ("posted", Value::Bool(c.posted)),
        ("sum", pairs_json(&c.sum)),
        ("checks", Value::List(c.checks.iter().map(check_json).collect())),
        ("notes", Value::List(c.notes.iter().map(check_json).collect())),
        ("action", act_opt(c.act.as_ref())),
        ("why", opt_value(c.why)),
        ("integrity", c.integrity.map_or(Value::Null, Value::Bool)),
        ("months", Value::List(c.months.iter().chain(&c.older).map(chip_value).collect())),
    ])
}

fn txn_row_json(t: &TxnRow) -> Value {
    Value::dict([
        ("role", Value::str(role::FOLD_ROW)),
        ("id", Value::str(&t.id)),
        ("date", Value::str(&t.date)),
        ("title", Value::str(&t.title)),
        ("meta", Value::List(t.meta.iter().map(Value::str).collect())),
        ("amount", Value::int(t.amount)),
        ("note", Value::List(t.note.iter().map(Value::str).collect())),
        ("href", Value::str(&t.href)),
        ("actions", Value::List(t.acts.iter().map(act_value).collect())),
    ])
}

fn rows_json(r: &[TxnRow]) -> Value {
    Value::List(r.iter().map(txn_row_json).collect())
}

fn ents_json(e: &[(String, String)]) -> Value {
    Value::List(e.iter().map(|(v, t)| Value::dict([("value", Value::str(v)), ("text", Value::str(t))])).collect())
}

fn review_json(r: &Review) -> Value {
    Value::dict([
        ("sum", pairs_json(&r.sum)),
        ("drafts", rows_json(&r.drafts)),
        ("post_all", act_opt(r.post_all.as_ref())),
        ("held", rows_json(&r.held)),
        (
            "groups",
            Value::List(
                r.groups
                    .iter()
                    .map(|g| {
                        Value::dict([
                            ("role", Value::str(role::BUNCH)),
                            ("code", Value::str(&g.code)),
                            ("title", Value::str(&g.title)),
                            ("now", Value::str(&g.now)),
                            ("side", Value::str(&g.side)),
                            ("count", Value::int(g.items.len() as i128)),
                            ("total", Value::int(g.total)),
                            ("items", Value::List(g.items.iter().map(Value::str).collect())),
                            ("account", Value::str(&g.account)),
                            ("entity", Value::str(&g.entity)),
                            ("save", Value::Bool(g.save)),
                            ("pattern", Value::str(&g.pattern)),
                            ("rule", Value::Bool(g.rule)),
                            ("hint", opt_value(g.hint.as_deref())),
                            ("actions", Value::List([&g.fix, &g.ok, &g.unv].into_iter().flatten().map(act_value).collect())),
                            ("rows", rows_json(&g.rows)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("singles", rows_json(&r.singles)),
        (
            "rules",
            Value::List(
                r.rules
                    .iter()
                    .map(|l| {
                        Value::dict([
                            ("pattern", Value::str(&l.pattern)),
                            ("side", Value::str(&l.side)),
                            ("what", Value::str(&l.what)),
                            ("action", act_opt(l.drop.as_ref())),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("categories", choices_json(&r.cats)),
        ("entities", ents_json(&r.ents)),
    ])
}

fn edit_line_json(l: &EditLine) -> Value {
    Value::dict([
        ("n", Value::str(&l.n)),
        ("account", Value::str(&l.account)),
        ("side", Value::str(&l.side)),
        ("amount", Value::str(&l.amount)),
        ("entity", Value::str(&l.entity)),
    ])
}

fn txn_json(t: &Txn) -> Value {
    Value::dict([
        ("id", Value::str(&t.id)),
        ("title", Value::str(&t.title)),
        ("state", Value::str(&t.state)),
        ("review", Value::str(&t.review)),
        ("sum", pairs_json(&t.sum)),
        ("facts", pairs_json(&t.facts)),
        ("adjusts", t.adjusts.as_ref().map_or(Value::Null, |(i, h)| Value::dict([("txn", Value::str(i)), ("href", Value::str(h))]))),
        (
            "lines",
            Value::List(
                t.lines
                    .iter()
                    .map(|l| {
                        Value::dict([
                            ("role", Value::str(role::LEDGER_LINE)),
                            ("n", Value::str(&l.n)),
                            ("account", Value::str(&l.account)),
                            ("name", Value::str(&l.name)),
                            ("entity", Value::str(&l.entity)),
                            ("amount", Value::int(l.amount)),
                            ("memo", Value::str(&l.memo)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("actions", Value::List(t.acts.iter().map(act_value).collect())),
        (
            "edit",
            t.edit.as_ref().map_or(Value::Null, |e| {
                Value::dict([
                    ("action", act_value(&e.act)),
                    ("date", Value::str(&e.date)),
                    ("counterparty", Value::str(&e.counterparty)),
                    ("memo", Value::str(&e.memo)),
                    ("lines", Value::List(e.lines.iter().map(edit_line_json).collect())),
                    ("accounts", choices_json(&e.accounts)),
                    ("entities", ents_json(&e.ents)),
                ])
            }),
        ),
        ("void", act_opt(t.void.as_ref())),
        (
            "receipts",
            Value::List(
                t.receipts
                    .iter()
                    .map(|r| {
                        Value::dict([
                            ("role", Value::str(role::LEDGER_RECEIPT)),
                            ("file", Value::str(&r.file)),
                            ("name", Value::str(&r.name)),
                            ("href", Value::str(&r.href)),
                            ("action", act_opt(r.drop.as_ref())),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("upload", act_opt(t.upload.as_ref())),
    ])
}

fn balances_json(b: &Balances) -> Value {
    Value::dict([
        ("sum", pairs_json(&b.sum)),
        ("today", Value::str(&b.today)),
        (
            "accounts",
            Value::List(
                b.cards
                    .iter()
                    .map(|c| {
                        Value::dict([
                            ("role", Value::str(role::LEDGER_BALANCE)),
                            ("code", Value::str(&c.code)),
                            ("name", Value::str(&c.name)),
                            ("type", Value::str(&c.kind)),
                            ("institution", Value::str(&c.institution)),
                            ("now", Value::int(c.now)),
                            ("checked", opt_value(c.checked.as_deref())),
                            ("off", Value::Bool(c.off)),
                            ("warn", Value::Bool(c.warn)),
                            ("action", act_opt(c.act.as_ref())),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

pub fn to_json(v: &LedgerView) -> Value {
    let page = match &v.page {
        Page::Inbox(i) => ("inbox", inbox_json(i)),
        Page::Close(c) => ("close", close_json(c)),
        Page::Review(r) => ("review", review_json(r)),
        Page::Txn(t) => ("txn", txn_json(t)),
        Page::Balances(b) => ("balances", balances_json(b)),
    };
    Value::dict([
        ("role", Value::str(role::LEDGER)),
        ("page", Value::str(v.page.code())),
        ("nav", Value::List(v.nav.iter().map(chip_value).collect())),
        ("old", Value::List(v.old.iter().map(|(t, h)| Value::dict([("text", Value::str(*t)), ("href", Value::str(h))])).collect())),
        page,
    ])
}

// --- .md ---

fn act_line(out: &mut String, a: &Act) {
    out.push_str(&crate::doc::act_line(a));
}

fn sum_md(out: &mut String, sum: &[(&'static str, String)]) {
    if !sum.is_empty() {
        let cells: Vec<String> = sum.iter().map(|(k, v)| format!("{k} {}", inline(v))).collect();
        out.push_str(&format!("{}\n\n", cells.join(" | ")));
    }
}

fn choices_md(out: &mut String, name: &str, c: &[Choice]) {
    let all: Vec<String> = c.iter().flat_map(|g| g.opts.iter().map(move |(v, t)| format!("{v} ({} {})", g.label, inline(t)))).collect();
    if !all.is_empty() {
        out.push_str(&format!("- {name}: {}\n", all.join(", ")));
    }
}

fn row_md(out: &mut String, r: &InRow) {
    let mut cells = vec![r.date.clone(), inline(&r.title), signed(r.amount)];
    cells.extend(r.meta.iter().map(|m| inline(m)));
    if !r.account.is_empty() {
        cells.push(format!("account={}", r.account));
    }
    if !r.entity.is_empty() {
        cells.push(format!("entity={}", r.entity));
    }
    out.push_str(&format!("- {} | #{}\n", cells.join(" | "), r.key));
    if let Some((t, h)) = &r.same {
        match h {
            Some(h) => out.push_str(&format!("  > {} [#{t}]({h})\n", words::LG_SAME_HINT)),
            None => out.push_str(&format!("  > {} #{t}\n", words::LG_SAME_HINT)),
        }
    }
    for a in [&r.accept, &r.same_act, &r.skip].into_iter().flatten() {
        out.push_str("  ");
        act_line(out, a);
    }
}

fn bunch_md(out: &mut String, b: &Bunch) {
    out.push_str(&format!("### {} | {} | {}\n\n", inline(&b.title), words::lg_count(b.rows.len()), signed(b.total)));
    if let Some(h) = &b.hint {
        out.push_str(&format!("> {}\n\n", inline(h)));
    }
    for r in &b.rows {
        row_md(out, r);
    }
    out.push('\n');
}

fn inbox_md(out: &mut String, i: &Inbox) {
    sum_md(out, &i.sum);
    if let Some(a) = &i.auto {
        act_line(out, a);
        out.push('\n');
    }
    if !i.links.is_empty() {
        out.push_str(&format!("## {}\n\n{}\n\n", words::LG_LINKS, words::LG_LINKS_NOTE));
        for l in &i.links {
            out.push_str(&format!("- {} | {}\n", inline(&l.label), words::lg_count(l.count)));
            if let Some(a) = &l.act {
                out.push_str("  ");
                act_line(out, a);
            }
        }
        choices_md(out, "account", &i.money);
        out.push('\n');
    }
    if !i.maps.is_empty() {
        out.push_str(&format!("## {}\n\n{}\n\n", words::LG_MAPS, words::LG_MAPS_NOTE));
        for m in &i.maps {
            out.push_str(&format!("- {} | {} {}\n", inline(&m.label), words::lg_side(&m.side), words::lg_count(m.count)));
            if let Some(a) = &m.act {
                out.push_str("  ");
                act_line(out, a);
            }
        }
        out.push('\n');
    }
    if !i.check.is_empty() {
        out.push_str(&format!("## {}\n\n{}\n\n", words::LG_CHECK, words::LG_CHECK_NOTE));
        for b in &i.check {
            bunch_md(out, b);
        }
    }
    if !i.sorted.is_empty() {
        out.push_str(&format!("## {}\n\n{}\n\n", words::LG_SORTED, words::LG_SORTED_NOTE));
        for b in &i.sorted {
            bunch_md(out, b);
        }
    }
    if !i.runs.is_empty() {
        out.push_str(&format!("## {}\n\n{}\n\n", words::LG_RUNS, words::LG_RUNS_NOTE));
        for r in &i.runs {
            let lock = if r.locked { format!(" | {}", words::LG_RUN_LOCKED) } else { String::new() };
            out.push_str(&format!("- {} | {} | {}{lock} | #{}\n", words::lg_run(r.n), signed(r.total), r.at, r.id));
            if let Some(a) = &r.undo {
                out.push_str("  ");
                act_line(out, a);
            }
        }
        out.push('\n');
    }
    if i.links.is_empty() && i.maps.is_empty() && i.check.is_empty() && i.sorted.is_empty() && i.runs.is_empty() {
        out.push_str(&format!("{}\n\n", words::LG_INBOX_EMPTY));
    }
    if !i.check.is_empty() || !i.sorted.is_empty() || !i.maps.is_empty() {
        out.push_str(&format!("### {}\n\n", words::LG_PICKS));
        choices_md(out, "category", &i.cats);
        let ents: Vec<String> = i.ents.iter().map(|(v, t)| format!("{v} ({})", inline(t))).collect();
        if !ents.is_empty() {
            out.push_str(&format!("- entity: {}\n", ents.join(", ")));
        }
        out.push('\n');
    }
}

fn check_md(out: &mut String, c: &Check) {
    let fix = c.fix.as_ref().map(|(t, h)| format!(" | [{t}]({h})")).unwrap_or_default();
    out.push_str(&format!("- {} | {}{fix}\n", c.title, inline(&c.state)));
    if let Some(h) = c.hint {
        out.push_str(&format!("  > {h}\n"));
    }
    for (t, h) in &c.lines {
        match h {
            Some(h) => out.push_str(&format!("  - [{}]({h})\n", inline(t))),
            None => out.push_str(&format!("  - {}\n", inline(t))),
        }
    }
    if c.more > 0 {
        out.push_str(&format!("  - {}\n", words::more(c.more)));
    }
}

fn close_md(out: &mut String, c: &Close) {
    out.push_str(&format!("## {}\n\n", c.label));
    if let Some(ok) = c.integrity {
        out.push_str(&format!("> {}\n\n", if ok { words::LG_INTEGRITY_OK } else { words::LG_INTEGRITY_BAD }));
    }
    sum_md(out, &c.sum);
    for ch in c.checks.iter().chain(&c.notes) {
        check_md(out, ch);
    }
    out.push('\n');
    if c.locked {
        out.push_str(&format!("{}\n\n", words::lg_locked_note(&c.label)));
    } else if let Some(w) = c.why {
        out.push_str(&format!("{w}\n\n"));
    }
    if let Some(a) = &c.act {
        act_line(out, a);
        out.push('\n');
    }
    out.push_str(&format!("## {}\n\n", words::LG_MONTHS));
    for m in c.months.iter().chain(&c.older) {
        if m.here {
            out.push_str(&format!("- **{}**\n", inline(&m.label)));
        } else {
            out.push_str(&format!("- [{}]({})\n", inline(&m.label), m.href));
        }
    }
    out.push('\n');
}

fn txn_row_md(out: &mut String, t: &TxnRow) {
    let mut cells = vec![t.date.clone(), inline(&t.title), signed(t.amount)];
    cells.extend(t.meta.iter().map(|m| inline(m)));
    out.push_str(&format!("- [{}]({}) | #{}\n", cells.join(" | "), t.href, t.id));
    if !t.note.is_empty() {
        out.push_str(&format!("  > {}\n", t.note.iter().map(|n| inline(n)).collect::<Vec<_>>().join(" | ")));
    }
    for a in &t.acts {
        out.push_str("  ");
        act_line(out, a);
    }
}

fn review_md(out: &mut String, r: &Review) {
    sum_md(out, &r.sum);
    let empty = r.drafts.is_empty() && r.held.is_empty() && r.groups.is_empty() && r.singles.is_empty();
    if empty {
        out.push_str(&format!("{}\n\n", words::LG_REVIEW_EMPTY));
    }
    if !r.drafts.is_empty() {
        out.push_str(&format!("## {}\n\n{}\n\n", words::LG_DRAFTS, words::LG_DRAFTS_NOTE));
        if let Some(a) = &r.post_all {
            act_line(out, a);
        }
        for t in &r.drafts {
            txn_row_md(out, t);
        }
        out.push('\n');
    }
    if !r.held.is_empty() {
        out.push_str(&format!("## {}\n\n{}\n\n", words::LG_HELD, words::LG_HELD_NOTE));
        for t in &r.held {
            txn_row_md(out, t);
        }
        out.push('\n');
    }
    if !r.groups.is_empty() {
        out.push_str(&format!("## {}\n\n{}\n\n", words::LG_GROUPS, words::LG_GROUPS_NOTE));
        for g in &r.groups {
            out.push_str(&format!(
                "### {} | {} | {} | {}\n\n",
                inline(&g.title),
                words::lg_count(g.items.len()),
                signed(g.total),
                inline(&words::lg_group_now(&g.now))
            ));
            if let Some(h) = &g.hint {
                out.push_str(&format!("> {}\n\n", inline(h)));
            }
            out.push_str(&format!("- it: {}\n", g.items.join(", ")));
            out.push_str(&format!("- category={} | entity={} | side={} | pattern={}\n", g.account, g.entity, g.side, inline(&g.pattern)));
            for a in [&g.fix, &g.ok, &g.unv].into_iter().flatten() {
                act_line(out, a);
            }
            for t in &g.rows {
                txn_row_md(out, t);
            }
            out.push('\n');
        }
    }
    if !r.singles.is_empty() {
        out.push_str(&format!("## {}\n\n{}\n\n", words::LG_SINGLES, words::LG_SINGLES_NOTE));
        for t in &r.singles {
            txn_row_md(out, t);
        }
        out.push('\n');
    }
    out.push_str(&format!("## {}\n\n{}\n\n", words::LG_RULES, words::LG_RULES_NOTE));
    if r.rules.is_empty() {
        out.push_str(&format!("{}\n", words::LG_RULES_EMPTY));
    }
    for l in &r.rules {
        out.push_str(&format!("- {} | {} | {}\n", inline(&l.pattern), words::lg_side(&l.side), inline(&l.what)));
        if let Some(a) = &l.drop {
            out.push_str("  ");
            act_line(out, a);
        }
    }
    out.push('\n');
    if !r.groups.is_empty() {
        out.push_str(&format!("### {}\n\n", words::LG_PICKS));
        choices_md(out, "category", &r.cats);
        let ents: Vec<String> = r.ents.iter().map(|(v, t)| format!("{v} ({})", inline(t))).collect();
        out.push_str(&format!("- entity: = ({}), {}\n\n", words::LG_KEEP, ents.join(", ")));
    }
}

fn txn_md(out: &mut String, t: &Txn) {
    out.push_str(&format!("## {}\n\n", inline(&t.title)));
    sum_md(out, &t.sum);
    for (k, v) in &t.facts {
        out.push_str(&format!("- {k}: {}\n", inline(v)));
    }
    if let Some((i, h)) = &t.adjusts {
        out.push_str(&format!("- {}: [#{i}]({h})\n", words::LG_T_ADJUSTS));
    }
    out.push_str(&format!("\n### {}\n\n", words::LG_LINES));
    for l in &t.lines {
        let side = if l.amount >= 0 { words::LG_DEBIT } else { words::LG_CREDIT };
        let mut cells = vec![inline(&l.name), format!("{side} {}", won(l.amount.abs()))];
        if !l.entity.is_empty() {
            cells.push(inline(&l.entity));
        }
        if !l.memo.is_empty() {
            cells.push(inline(&l.memo));
        }
        out.push_str(&format!("- {} | {} | {}\n", l.n, l.account, cells.join(" | ")));
    }
    out.push('\n');
    for a in &t.acts {
        act_line(out, a);
    }
    if let Some(e) = &t.edit {
        out.push_str(&format!("\n### {}\n\n{}\n\n", words::LG_EDIT, words::LG_EDIT_NOTE));
        act_line(out, &e.act);
        out.push_str("- date, counterparty, memo, reason, l<i>.n, l<i>.account, l<i>.side (debit, credit), l<i>.amount, l<i>.entity\n");
        choices_md(out, "account", &e.accounts);
    }
    if let Some(a) = &t.void {
        out.push_str(&format!("\n### {}\n\n{}\n\n", words::LG_VOID, words::LG_VOID_NOTE));
        act_line(out, a);
    }
    out.push_str(&format!("\n### {}\n\n", words::LG_RECEIPTS));
    if t.receipts.is_empty() {
        out.push_str(&format!("{}\n", words::LG_RECEIPTS_NONE));
    }
    for r in &t.receipts {
        out.push_str(&format!("- [{}]({})\n", inline(&r.name), r.href));
        if let Some(a) = &r.drop {
            out.push_str("  ");
            act_line(out, a);
        }
    }
    if let Some(a) = &t.upload {
        act_line(out, a);
    }
    out.push('\n');
}

fn balances_md(out: &mut String, b: &Balances) {
    sum_md(out, &b.sum);
    out.push_str(&format!("{}\n\n", words::LG_BAL_NOTE));
    if b.cards.is_empty() {
        out.push_str(&format!("{}\n\n", words::LG_BAL_EMPTY));
    }
    for c in &b.cards {
        let label = if c.kind == "liability" { words::LG_BAL_OWED } else { words::LG_BAL_NOW };
        let check = c.checked.clone().unwrap_or_else(|| words::LG_BAL_NONE.to_owned());
        let warn = if c.warn { format!(" | {}", words::LG_BAL_WARN) } else { String::new() };
        out.push_str(&format!("- {} | {label} {} | {}{warn} | {}\n", inline(&c.name), won(c.now), inline(&check), c.code));
        if let Some(a) = &c.act {
            out.push_str("  ");
            act_line(out, a);
        }
    }
    out.push('\n');
}

pub fn to_md(v: &LedgerView) -> String {
    let mut out = String::new();
    let nav: Vec<String> = v
        .nav
        .iter()
        .map(|c| {
            let label = match c.count {
                Some(k) => format!("{} {k}", inline(&c.label)),
                None => inline(&c.label),
            };
            if c.here { format!("**{label}**") } else { format!("[{label}]({}.md)", c.href) }
        })
        .collect();
    out.push_str(&format!("{}\n\n", nav.join(" | ")));
    if !v.old.is_empty() {
        let old: Vec<String> = v.old.iter().map(|(t, h)| format!("[{t}]({h})")).collect();
        out.push_str(&format!("{}: {}\n\n", words::LG_OLD, old.join(" | ")));
    }
    match &v.page {
        Page::Inbox(i) => inbox_md(&mut out, i),
        Page::Close(c) => close_md(&mut out, c),
        Page::Review(r) => review_md(&mut out, r),
        Page::Txn(t) => txn_md(&mut out, t),
        Page::Balances(b) => balances_md(&mut out, b),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_and_dates_read_plainly() {
        assert_eq!(won(0), "0");
        assert_eq!(won(1234567), "1,234,567");
        assert_eq!(won(-4500), "-4,500");
        assert_eq!(signed(12000), "+12,000");
        assert_eq!(signed(-12000), "-12,000");
        assert_eq!(amount_class(-1), "out");
        assert_eq!(month_label("2026-12"), "2026년 12월");
        assert_eq!(month_label("2026-01"), "2026년 1월");
        assert_eq!(short_day("2026-12-07"), "12.07");
        assert_eq!(hour_min("13:20:00"), "13:20");
    }

    #[test]
    fn keys_and_months_take_only_plain_values() {
        assert_eq!(row_key("12-3"), Some(("12", "3")));
        for bad in ["12", "-3", "12-", "a-3", "0-1", "1-2-3", "1-02"] {
            assert_eq!(row_key(bad), None, "{bad}");
        }
        assert!(is_month("2026-12") && is_month("2027-01"));
        for bad in ["2026-13", "2026-00", "2026-1", "26-12", "2026/12", "2026-12-01"] {
            assert!(!is_month(bad), "{bad}");
        }
    }
}
