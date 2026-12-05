//! 옛 원장(구글시트 「원장」·「계좌」 탭을 CSV 로 받은 것)을 장부 이관 플랜으로 바꾼다(모듈 ledger, L2).
//!
//! 옛 원장은 단식이다(한 줄 = 금액 하나, 통장·카드에서 본 부호). 여기서 복식 거래(줄 합 0)로 바꾼다:
//! - expense·income: 계좌 줄 +금액, 분류 계정 줄 −금액(주체는 분류 줄에)
//! - reimbursement(배우자 분담 입금): 분류 대신 「배우자 분담(상계)」 계정 [`OFFSET`]. 원래 분류는 줄 메모에
//! - debt_repayment: 분류(DEBT.*) 부채 계정 / card_payment: 그 카드(부채) 계정
//! - transfer_self: 같은 날·반대 금액·다른 계좌의 짝은 거래 하나로, 짝이 없으면 범위 밖 계좌([`OUTSIDE`]·[`PENSION`])
//! - duplicate: 거래를 만들지 않는다(옛 줄 기록과 가져온 줄로만 남는다)
//! - receivable·receivable_settlement: 미수금 계정 [`RECEIVABLE`]
//!
//! 옛 분류가 흐름과 어긋난 줄(지출로 잡힌 할부, 부채상환으로 잡힌 이자, 손익 밖 미수)은 시트 숫자와 같게 「이관 보류」
//! 계정([`HOLD`])에 넣고 검토 필요로 둔다. 고치는 것은 대사가 맞은 뒤 조정 거래로 한다(시트와 같음과 고친 것을 섞지 않게).
//! 금액은 모두 원 단위 정수다. 플랜의 숫자를 DB 가 다시 세어 `expect` 와 다르면 넣지 않는다(`ledger.migrate`).

use std::collections::{BTreeMap, HashMap};

use engram_core::json::Value;
use indexmap::IndexMap;

/// 배우자 분담 입금을 받는 비용 차감 계정.
pub const OFFSET: &str = "EXP.OFFSET.SPOUSE";
/// 짝 없는 본인 이체의 상대(범위 밖 본인 계좌).
pub const OUTSIDE: &str = "EXT.SELF";
/// 연금저축 이체의 상대.
pub const PENSION: &str = "EXT.PENSION";
/// 미수금(배우자 분담) 계정. 옛 분류 코드를 그대로 쓴다.
pub const RECEIVABLE: &str = "AR.SPOUSE.SETTLE";
/// 흐름과 분류가 어긋난 줄을 시트 숫자 그대로 받아 두는 계정: (흐름, 코드, 이름, 종류).
pub const HOLD: [(&str, &str, &str, &str); 3] = [
    ("expense", "EXP.MIGRATE.HOLD", "가져오기 보류(지출)", "expense"),
    ("debt_repayment", "DEBT.MIGRATE.HOLD", "가져오기 보류(부채)", "liability"),
    ("receivable", "EQ.MIGRATE.HOLD", "가져오기 보류(미수)", "equity"),
];

const NEED: [&str; 16] = [
    "txn_id",
    "date",
    "time",
    "period",
    "flow_type",
    "amount_krw",
    "currency",
    "account_id",
    "counterparty",
    "category_code",
    "category_l1",
    "category_l2",
    "scope",
    "review_status",
    "memo",
    "legacy_class",
];

/// 시트가 계산한 대사 숫자(월별요약 탭). 원 단위.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Totals {
    pub rows: i64,
    pub sum: i64,
    pub income: i64,
    pub expense: i64,
    pub offset: i64,
    pub debt: i64,
}

pub const TOTAL_KEYS: [&str; 6] = ["rows", "sum", "income", "expense", "offset", "debt"];

impl Totals {
    pub fn get(&self, k: &str) -> i64 {
        match k {
            "rows" => self.rows,
            "sum" => self.sum,
            "income" => self.income,
            "expense" => self.expense,
            "offset" => self.offset,
            _ => self.debt,
        }
    }

    /// `rows=1,sum=-2,...` 여섯 칸 모두.
    pub fn parse(s: &str) -> Result<Totals, String> {
        let mut t = Totals::default();
        let mut seen = Vec::new();
        for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (k, v) = part.split_once('=').ok_or_else(|| format!("--expect 칸이 이름=값 이 아님: {part}"))?;
            let n = amount(v).ok_or_else(|| format!("--expect {k} 가 정수가 아님: {v}"))?;
            match k.trim() {
                "rows" => t.rows = n,
                "sum" => t.sum = n,
                "income" => t.income = n,
                "expense" => t.expense = n,
                "offset" => t.offset = n,
                "debt" => t.debt = n,
                other => return Err(format!("--expect 에 모르는 칸: {other}")),
            }
            seen.push(k.trim().to_owned());
        }
        let missing: Vec<_> = TOTAL_KEYS.iter().filter(|k| !seen.iter().any(|s| s == *k)).collect();
        if !missing.is_empty() {
            return Err(format!("--expect 에 빠진 칸: {missing:?}"));
        }
        Ok(t)
    }

    pub fn value(&self) -> Value {
        Value::Dict(TOTAL_KEYS.iter().map(|k| ((*k).to_owned(), Value::int(self.get(k).into()))).collect())
    }
}

/// `"-4,100"`·`"164"` → 원. 빈 글이나 소수는 받지 않는다.
pub fn amount(s: &str) -> Option<i64> {
    let t: String = s.trim().chars().filter(|c| *c != ',').collect();
    let digits = t.strip_prefix('-').unwrap_or(&t);
    if digits.is_empty() || digits.len() > 15 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse().ok()
}

/// RFC 4180 CSV(따옴표 안의 쉼표·줄바꿈, `""`). 앞의 BOM 은 버린다. 빈 줄은 건너뛴다.
pub fn parse_csv(text: &str) -> Result<Vec<Vec<String>>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => quoted = false,
                _ => cell.push(c),
            }
            continue;
        }
        match c {
            '"' if cell.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut cell)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                if !(row.len() == 1 && row[0].is_empty()) {
                    rows.push(std::mem::take(&mut row));
                }
                row.clear();
            }
            _ => cell.push(c),
        }
    }
    if quoted {
        return Err("CSV 따옴표가 닫히지 않음".to_owned());
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    Ok(rows)
}

/// 머리 줄 이름으로 읽는 표.
fn table(text: &str, need: &[&str], what: &str) -> Result<Vec<HashMap<String, String>>, String> {
    let mut rows = parse_csv(text)?.into_iter();
    let head = rows.next().ok_or_else(|| format!("{what}: 빈 파일"))?;
    let head: Vec<String> = head.iter().map(|h| h.trim().to_owned()).collect();
    let missing: Vec<_> = need.iter().filter(|n| !head.iter().any(|h| h == *n)).collect();
    if !missing.is_empty() {
        return Err(format!("{what}: 칸이 없음 {missing:?}"));
    }
    Ok(rows.map(|r| head.iter().enumerate().map(|(i, h)| (h.clone(), r.get(i).map_or("", |s| s.trim()).to_owned())).collect()).collect())
}

/// 옛 원장 한 줄.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub date: String,
    pub time: Option<String>,
    pub flow: String,
    pub amount: i64,
    pub account: String,
    pub counterparty: String,
    pub category: String,
    pub cat_name: String,
    pub scope: String,
    pub needs_review: bool,
    pub memo: String,
    pub class: String,
    pub raw: IndexMap<String, Value>,
}

/// 옛 계좌 한 줄(「계좌」 탭).
#[derive(Clone, Debug)]
pub struct SheetAccount {
    pub id: String,
    pub kind: String,
    pub institution: String,
    pub label: String,
}

fn iso_day(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && s.bytes().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// `2:43:53` → `02:43:53`. 빈 칸은 없음.
fn clock(s: &str) -> Result<Option<String>, String> {
    if s.is_empty() {
        return Ok(None);
    }
    let parts: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || p.len() > 2 || !p.bytes().all(|b| b.is_ascii_digit())) {
        return Err(format!("시각이 아님: {s}"));
    }
    Ok(Some(parts.iter().map(|p| format!("{p:0>2}")).collect::<Vec<_>>().join(":")))
}

pub fn read_ledger(text: &str) -> Result<Vec<Row>, String> {
    let mut out = Vec::new();
    for (i, r) in table(text, &NEED, "원장")?.into_iter().enumerate() {
        let n = i + 2;
        let g = |k: &str| r.get(k).cloned().unwrap_or_default();
        let id = g("txn_id");
        if id.is_empty() || id.len() > 40 || !id.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-') {
            return Err(format!("원장 {n}줄: txn_id 가 맞지 않음 ({id})"));
        }
        if !iso_day(&g("date")) {
            return Err(format!("원장 {n}줄 {id}: date 가 YYYY-MM-DD 가 아님"));
        }
        if g("currency") != "KRW" {
            return Err(format!("원장 {n}줄 {id}: KRW 가 아님(외화는 아직 받지 않음)"));
        }
        let amt = amount(&g("amount_krw")).ok_or_else(|| format!("원장 {n}줄 {id}: amount_krw 가 정수가 아님"))?;
        let (l1, l2) = (g("category_l1"), g("category_l2"));
        let cat_name = match (l1.is_empty(), l2.is_empty()) {
            (false, false) => format!("{l1} - {l2}"),
            (false, true) => l1,
            _ => g("category_code"),
        };
        let mut keys: Vec<&String> = r.keys().collect();
        keys.sort_by_key(|k| NEED.iter().position(|n| n == *k).unwrap_or(usize::MAX));
        let raw = keys.into_iter().map(|k| (k.clone(), Value::str(&r[k]))).collect();
        out.push(Row {
            id,
            date: g("date"),
            time: clock(&g("time")).map_err(|e| format!("원장 {n}줄: {e}"))?,
            flow: g("flow_type"),
            amount: amt,
            account: g("account_id"),
            counterparty: g("counterparty"),
            category: g("category_code"),
            cat_name,
            scope: g("scope"),
            needs_review: g("review_status") == "needs_review",
            memo: g("memo"),
            class: g("legacy_class"),
            raw,
        });
    }
    let mut seen = std::collections::HashSet::new();
    if let Some(dup) = out.iter().find(|r| !seen.insert(r.id.clone())) {
        return Err(format!("원장: txn_id 가 겹침 ({})", dup.id));
    }
    Ok(out)
}

pub fn read_accounts(text: &str) -> Result<Vec<SheetAccount>, String> {
    table(text, &["account_id", "type", "institution", "label"], "계좌")?
        .into_iter()
        .map(|r| {
            let a = SheetAccount {
                id: r["account_id"].clone(),
                kind: r["type"].clone(),
                institution: r["institution"].clone(),
                label: r["label"].clone(),
            };
            if !matches!(a.kind.as_str(), "bank" | "debit_card" | "credit_card" | "virtual") {
                return Err(format!("계좌 {}: 모르는 종류 {}", a.id, a.kind));
            }
            Ok(a)
        })
        .collect()
}

/// 시트 숫자를 CSV 에서 다시 센다(월별요약의 정의: 수입·총지출·분담·부채상환).
pub fn sheet_totals(rows: &[Row]) -> Totals {
    let by = |f: &str| rows.iter().filter(|r| r.flow == f).map(|r| r.amount).sum::<i64>();
    Totals {
        rows: rows.len() as i64,
        sum: rows.iter().map(|r| r.amount).sum(),
        income: by("income"),
        expense: -by("expense"),
        offset: by("reimbursement"),
        debt: -by("debt_repayment"),
    }
}

/// 만든 계정 하나(코드 → 이름·종류·기관).
#[derive(Clone, Debug)]
struct Acct {
    name: String,
    kind: &'static str,
    institution: String,
}

struct Builder<'a> {
    sheet: &'a [SheetAccount],
    same: &'a BTreeMap<String, String>,
    accounts: IndexMap<String, Acct>,
    entities: IndexMap<&'static str, (&'static str, &'static str)>,
    held: Vec<String>,
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

impl Builder<'_> {
    fn add(&mut self, code: &str, name: &str, kind: &'static str, institution: &str) -> Result<String, String> {
        if let Some(a) = self.accounts.get(code) {
            if a.kind != kind {
                return Err(format!("계정 {code} 가 {} 와 {kind} 둘로 쓰임", a.kind));
            }
        } else {
            self.accounts.insert(code.to_owned(), Acct { name: cut(name, 80), kind, institution: cut(institution, 80) });
        }
        Ok(code.to_owned())
    }

    /// 옛 계좌(통장·카드) → 자산·부채 계정. `--same` 으로 같은 돈으로 묶은 계좌는 그쪽 계정이 된다.
    fn money(&mut self, id: &str, row: &str) -> Result<String, String> {
        let id = self.same.get(id).map_or(id, String::as_str);
        let a = self.sheet.iter().find(|a| a.id == id).ok_or_else(|| format!("{row}: 계좌 탭에 없는 계좌 {id}"))?;
        let kind = match a.kind.as_str() {
            "bank" | "debit_card" => "asset",
            "credit_card" => "liability",
            _ => return Err(format!("{row}: 돈이 오가는 계좌가 아님 {id}({})", a.kind)),
        };
        let (name, inst) = (if a.label.is_empty() { a.id.clone() } else { a.label.clone() }, a.institution.clone());
        self.add(id, &name, kind, &inst)
    }

    /// 옛 분류 → 손익·부채·미수 계정. 흐름이 바라는 종류와 다르면 이관 보류 계정.
    fn category(&mut self, r: &Row, want: &'static str) -> Result<String, String> {
        let kind = match r.category.split('.').next().unwrap_or("") {
            "EXP" => "expense",
            "INC" => "income",
            "DEBT" => "liability",
            "AR" => "asset",
            _ => "",
        };
        if kind == want {
            return self.add(&r.category, &r.cat_name, kind, "");
        }
        self.hold(r)
    }

    fn hold(&mut self, r: &Row) -> Result<String, String> {
        let (_, code, name, kind) =
            HOLD.iter().find(|h| h.0 == r.flow).ok_or_else(|| format!("{}: {} 흐름에 맞지 않는 분류 {}", r.id, r.flow, r.category))?;
        self.held.push(r.id.clone());
        self.add(code, name, kind, "")
    }

    fn entity(&mut self, scope: &str) -> Option<&'static str> {
        let (code, name, kind) = match scope {
            "household" => ("household", "가구", "household"),
            "business" => ("business", "본인 사업", "business"),
            "spouse" => ("spouse", "배우자 사업", "spouse_business"),
            _ => return None,
        };
        self.entities.insert(code, (name, kind));
        Some(code)
    }

    /// 카드대금 줄의 카드. XFER.CARDPAY.<X> 의 X 가 계좌 번호 조각과 같은 신용카드, 취소 환급(REFUND)은 거래처가 기관인 카드.
    fn card(&mut self, r: &Row) -> Result<String, String> {
        let tag = r.category.strip_prefix("XFER.CARDPAY.").ok_or_else(|| format!("{}: 카드대금 분류가 아님 {}", r.id, r.category))?;
        let found: Vec<&SheetAccount> = self
            .sheet
            .iter()
            .filter(|a| a.kind == "credit_card")
            .filter(|a| {
                if tag == "REFUND" {
                    !a.institution.is_empty() && (r.counterparty.contains(&a.institution) || a.institution.contains(&r.counterparty))
                } else {
                    a.id.split('-').any(|p| p == tag)
                }
            })
            .collect();
        match found.as_slice() {
            [a] => {
                let id = a.id.clone();
                self.money(&id, &r.id)
            }
            _ => Err(format!("{}: 카드를 하나로 정하지 못함({} {}, 후보 {}개)", r.id, r.category, r.counterparty, found.len())),
        }
    }
}

fn line(account: &str, amount: i64, entity: Option<&str>, memo: &str) -> Value {
    let mut m = IndexMap::new();
    m.insert("account".to_owned(), Value::str(account));
    m.insert("amount".to_owned(), Value::int(amount.into()));
    if let Some(e) = entity {
        m.insert("entity".to_owned(), Value::str(e));
    }
    if !memo.is_empty() {
        m.insert("memo".to_owned(), Value::str(cut(memo, 200)));
    }
    Value::Dict(m)
}

/// 이관 플랜과 요약.
pub struct Plan {
    pub body: IndexMap<String, Value>,
    pub txns: usize,
    pub pairs: usize,
    pub duplicates: usize,
    pub held: Vec<String>,
    /// 귀속월(period)이 거래일의 달과 다른 줄. 장부는 거래일로 달을 센다
    pub shifted: usize,
}

/// `same`: 같은 돈으로 볼 계좌(체크카드 → 그 통장).
pub fn build(
    rows: &[Row],
    sheet: &[SheetAccount],
    same: &BTreeMap<String, String>,
    expect: Totals,
    fingerprint: &str,
) -> Result<Plan, String> {
    for (from, to) in same {
        for id in [from, to] {
            if !sheet.iter().any(|a| &a.id == id) {
                return Err(format!("--same: 계좌 탭에 없는 계좌 {id}"));
            }
        }
    }
    let mut b = Builder { sheet, same, accounts: IndexMap::new(), entities: IndexMap::new(), held: Vec::new() };
    // 본인 이체 짝: 같은 날, 반대 금액, (묶은 뒤) 다른 계좌. 앞에서부터 처음 맞는 것과 짝짓는다
    let canon = |id: &str| same.get(id).cloned().unwrap_or_else(|| id.to_owned());
    let selfs: Vec<usize> =
        (0..rows.len()).filter(|&i| rows[i].flow == "transfer_self" && rows[i].category != "XFER.SELF.PENSION").collect();
    let mut mate: HashMap<usize, usize> = HashMap::new();
    for (x, &i) in selfs.iter().enumerate() {
        if mate.contains_key(&i) {
            continue;
        }
        if let Some(&j) = selfs[x + 1..].iter().find(|&&j| {
            !mate.contains_key(&j)
                && rows[j].date == rows[i].date
                && rows[j].amount == -rows[i].amount
                && canon(&rows[j].account) != canon(&rows[i].account)
        }) {
            mate.insert(i, j);
            mate.insert(j, i);
        }
    }

    let mut txns = Vec::new();
    let mut legacy = Vec::new();
    let mut key_of: HashMap<usize, String> = HashMap::new();
    let mut duplicates = 0;
    for (i, r) in rows.iter().enumerate() {
        if r.amount == 0 && r.flow != "duplicate" {
            return Err(format!("{}: 금액이 0", r.id));
        }
        let ent = b.entity(&r.scope);
        let undecided = matches!(r.scope.as_str(), "business_candidate" | "unclassified");
        if ent.is_none() && !undecided {
            return Err(format!("{}: 모르는 scope {}", r.id, r.scope));
        }
        let held_before = b.held.len();
        let lines = match r.flow.as_str() {
            "duplicate" => {
                duplicates += 1;
                None
            }
            "expense" | "income" => {
                let acct = b.money(&r.account, &r.id)?;
                let cat = b.category(r, if r.flow == "expense" { "expense" } else { "income" })?;
                Some(vec![line(&acct, r.amount, None, ""), line(&cat, -r.amount, ent, "")])
            }
            "reimbursement" => {
                let acct = b.money(&r.account, &r.id)?;
                let off = b.add(OFFSET, "배우자 분담금", "expense", "")?;
                Some(vec![line(&acct, r.amount, None, ""), line(&off, -r.amount, ent, &r.category)])
            }
            "debt_repayment" => {
                let acct = b.money(&r.account, &r.id)?;
                let cat = b.category(r, "liability")?;
                Some(vec![line(&acct, r.amount, None, ""), line(&cat, -r.amount, ent, "")])
            }
            "card_payment" => {
                let acct = b.money(&r.account, &r.id)?;
                let card = b.card(r)?;
                Some(vec![line(&acct, r.amount, None, ""), line(&card, -r.amount, None, "")])
            }
            "transfer_self" => match mate.get(&i) {
                Some(&j) if j < i => None,
                Some(&j) => {
                    let (a, c) = (b.money(&r.account, &r.id)?, b.money(&rows[j].account, &rows[j].id)?);
                    Some(vec![line(&a, r.amount, None, ""), line(&c, rows[j].amount, None, "")])
                }
                None => {
                    let acct = b.money(&r.account, &r.id)?;
                    let other = if r.category == "XFER.SELF.PENSION" {
                        b.add(PENSION, "연금저축", "asset", "")?
                    } else {
                        b.add(OUTSIDE, "기타 본인 계좌", "asset", "")?
                    };
                    Some(vec![line(&acct, r.amount, None, ""), line(&other, -r.amount, None, "")])
                }
            },
            "receivable" => {
                let ar = b.add(RECEIVABLE, "배우자 분담 미수금", "asset", "")?;
                let hold = b.hold(r)?;
                Some(vec![line(&ar, r.amount, None, ""), line(&hold, -r.amount, ent, &r.category)])
            }
            "receivable_settlement" => {
                let acct = b.money(&r.account, &r.id)?;
                if r.category != RECEIVABLE {
                    return Err(format!("{}: 미수 회수 분류가 {RECEIVABLE} 가 아님", r.id));
                }
                let ar = b.add(RECEIVABLE, "배우자 분담 미수금", "asset", "")?;
                Some(vec![line(&acct, r.amount, None, ""), line(&ar, -r.amount, None, "")])
            }
            other => return Err(format!("{}: 모르는 flow_type {other}", r.id)),
        };
        let key = match (r.flow.as_str(), mate.get(&i)) {
            ("duplicate", _) => None,
            ("transfer_self", Some(&j)) if j < i => key_of.get(&j).cloned(),
            _ => Some(r.id.clone()),
        };
        if let Some(k) = &key {
            key_of.insert(i, k.clone());
        }
        if let Some(lines) = lines {
            let mut memo = String::new();
            if undecided {
                memo.push_str(if r.scope == "unclassified" { "[미분류] " } else { "[사업 후보] " });
            }
            if b.held.len() > held_before {
                memo.push_str("[이관 보류: 분류 고칠 것] ");
            }
            memo.push_str(&r.memo);
            let needs = r.needs_review || undecided || b.held.len() > held_before || mate.get(&i).is_some_and(|&j| rows[j].needs_review);
            let mut t = IndexMap::new();
            t.insert("key".to_owned(), Value::str(&r.id));
            t.insert("date".to_owned(), Value::str(&r.date));
            t.insert("time".to_owned(), r.time.as_ref().map_or(Value::Null, Value::str));
            t.insert("memo".to_owned(), Value::str(cut(&memo, 500)));
            t.insert("counterparty".to_owned(), Value::str(cut(&r.counterparty, 200)));
            t.insert("review".to_owned(), Value::str(if needs { "needs_review" } else { "confirmed" }));
            t.insert("lines".to_owned(), Value::List(lines));
            txns.push(Value::Dict(t));
        }
        let mut l = IndexMap::new();
        l.insert("legacy_id".to_owned(), Value::str(&r.id));
        l.insert("key".to_owned(), key.map_or(Value::Null, Value::Str));
        l.insert("category".to_owned(), Value::str(&r.category));
        l.insert("class".to_owned(), Value::str(&r.class));
        l.insert("flow_type".to_owned(), Value::str(&r.flow));
        l.insert("amount_krw".to_owned(), Value::int(r.amount.into()));
        l.insert("raw".to_owned(), Value::Dict(r.raw.clone()));
        legacy.push(Value::Dict(l));
    }

    let shifted = rows
        .iter()
        .filter(|r| matches!(r.raw.get("period"), Some(Value::Str(p)) if !p.is_empty() && !r.date.starts_with(p.as_str())))
        .count();
    let mut body = IndexMap::new();
    body.insert("fingerprint".to_owned(), Value::str(fingerprint));
    body.insert("expect".to_owned(), expect.value());
    let ents = b
        .entities
        .iter()
        .map(|(code, (name, kind))| Value::dict([("code", Value::str(*code)), ("name", Value::str(*name)), ("kind", Value::str(*kind))]))
        .collect();
    body.insert("entities".to_owned(), Value::List(ents));
    let accts = b
        .accounts
        .iter()
        .map(|(code, a)| {
            let mut m = IndexMap::new();
            m.insert("code".to_owned(), Value::str(code));
            m.insert("name".to_owned(), Value::str(&a.name));
            m.insert("type".to_owned(), Value::str(a.kind));
            if !a.institution.is_empty() && a.institution != "-" {
                m.insert("institution".to_owned(), Value::str(&a.institution));
            }
            Value::Dict(m)
        })
        .collect();
    body.insert("accounts".to_owned(), Value::List(accts));
    let n = txns.len();
    body.insert("txns".to_owned(), Value::List(txns));
    body.insert("legacy".to_owned(), Value::List(legacy));
    Ok(Plan { body, txns: n, pairs: mate.len() / 2, duplicates, held: b.held, shifted })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCOUNTS: &str = "account_id,type,institution,label\n\
        BANK-A,bank,가은행,가 통장\nBANK-B,bank,나은행,나 통장\nCARD-H-1,credit_card,현대카드,현대\n\
        CARD-CHK,debit_card,가은행,체크\nNONE,virtual,-,없음\n";

    fn ledger(lines: &[&str]) -> String {
        let mut s = NEED.join(",");
        s.push('\n');
        for l in lines {
            s.push_str(l);
            s.push('\n');
        }
        s
    }

    // txn_id,date,time,period,flow_type,amount_krw,currency,account_id,counterparty,category_code,l1,l2,scope,review,memo,class
    const ROWS: [&str; 12] = [
        "T-1,2026-01-01,,2026-01,expense,\"-4,100\",KRW,CARD-H-1,카페,EXP.FOOD.CAFE,식비,카페,household,confirmed,,c",
        "T-2,2026-01-01,2:43:53,2026-01,income,164,KRW,BANK-A,이자,INC.FIN.INTEREST,수입,이자,household,confirmed,,c",
        "T-3,2026-01-02,,2026-01,reimbursement,\"2,000\",KRW,BANK-A,배우자,EXP.FOOD.DELIVERY,식비,배달,household,confirmed,,c",
        "T-4,2026-01-03,,2026-01,card_payment,\"-4,100\",KRW,BANK-A,현대카드,XFER.CARDPAY.H,카드대금,현대,household,confirmed,,c",
        "T-5,2026-01-04,,2026-01,transfer_self,-500,KRW,BANK-A,나,XFER.SELF.OUT,이체,출금,household,confirmed,,c",
        "T-6,2026-01-04,,2026-01,transfer_self,500,KRW,BANK-B,나,XFER.SELF.IN,이체,입금,household,needs_review,,c",
        "T-7,2026-01-05,,2026-01,transfer_self,-70,KRW,BANK-A,나,XFER.SELF.OUT,이체,출금,household,confirmed,,c",
        "T-8,2026-01-06,,2026-01,duplicate,-300,KRW,BANK-A,체크,DUP.CHECKCARD,중복,체크,household,confirmed,,c",
        "T-9,2026-01-06,,2026-01,expense,-300,KRW,CARD-CHK,가게,EXP.SAAS.X,구독,SaaS,business_candidate,confirmed,\"메모, 쉼표\",c",
        "T-10,2026-01-07,,2026-01,debt_repayment,-90,KRW,BANK-B,은행,EXP.FIN.INTEREST,금융,이자,household,confirmed,,c",
        "T-11,2026-01-08,,2026-01,receivable,200,KRW,NONE,배우자,EXP.MED.FAMILY,의료,가족,household,confirmed,,c",
        "T-12,2026-02-01,,2026-01,receivable_settlement,200,KRW,BANK-A,배우자,AR.SPOUSE.SETTLE,미수,회수,household,confirmed,,c",
    ];

    fn plan(same: &[(&str, &str)]) -> Plan {
        let rows = read_ledger(&ledger(&ROWS)).unwrap();
        let sheet = read_accounts(ACCOUNTS).unwrap();
        let same = same.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect();
        build(&rows, &sheet, &same, sheet_totals(&rows), &"0".repeat(64)).unwrap()
    }

    fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
        let Value::Dict(m) = v else { return None };
        m.get(k)
    }

    fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
        match get(v, k) {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        }
    }

    fn txn<'a>(p: &'a Plan, key: &str) -> &'a Value {
        let Value::List(ts) = &p.body["txns"] else { panic!() };
        ts.iter().find(|t| text(t, "key") == Some(key)).unwrap_or_else(|| panic!("{key}"))
    }

    fn lines(p: &Plan, key: &str) -> Vec<(String, i64)> {
        let Some(Value::List(ls)) = get(txn(p, key), "lines") else { panic!() };
        ls.iter()
            .map(|l| {
                let Some(Value::Int(n)) = get(l, "amount") else { panic!() };
                (text(l, "account").unwrap().to_owned(), n.parse().unwrap())
            })
            .collect()
    }

    #[test]
    fn csv_quotes_commas_and_newlines() {
        let got = parse_csv("\u{feff}a,b\n\"1,2\",\"x \"\"y\"\"\nz\"\r\n\n3,\n").unwrap();
        assert_eq!(got, vec![vec!["a", "b"], vec!["1,2", "x \"y\"\nz"], vec!["3", ""]]);
        assert!(parse_csv("\"open").is_err());
        assert_eq!(amount("-4,100"), Some(-4100));
        assert_eq!(amount("1.5"), None);
        assert_eq!(amount(""), None);
        assert_eq!(clock("2:43:53").unwrap().as_deref(), Some("02:43:53"));
    }

    #[test]
    fn totals_follow_the_sheet_definitions() {
        let rows = read_ledger(&ledger(&ROWS)).unwrap();
        let t = sheet_totals(&rows);
        assert_eq!(
            t,
            Totals {
                rows: 12,
                sum: -4100 + 164 + 2000 - 4100 - 500 + 500 - 70 - 300 - 300 - 90 + 200 + 200,
                income: 164,
                expense: 4400,
                offset: 2000,
                debt: 90
            }
        );
        assert_eq!(Totals::parse("rows=12,sum=1,income=2,expense=3,offset=4,debt=-5").unwrap().debt, -5);
        assert!(Totals::parse("rows=12").is_err());
    }

    #[test]
    fn rows_become_balanced_double_entry() {
        let p = plan(&[]);
        assert_eq!(lines(&p, "T-1"), vec![("CARD-H-1".into(), -4100), ("EXP.FOOD.CAFE".into(), 4100)]);
        assert_eq!(lines(&p, "T-2"), vec![("BANK-A".into(), 164), ("INC.FIN.INTEREST".into(), -164)]);
        assert_eq!(lines(&p, "T-3"), vec![("BANK-A".into(), 2000), (OFFSET.into(), -2000)]);
        assert_eq!(lines(&p, "T-4"), vec![("BANK-A".into(), -4100), ("CARD-H-1".into(), 4100)]);
        // 짝 이체는 하나로, 짝의 검토 필요도 따라온다
        assert_eq!(lines(&p, "T-5"), vec![("BANK-A".into(), -500), ("BANK-B".into(), 500)]);
        assert_eq!(text(txn(&p, "T-5"), "review"), Some("needs_review"));
        assert_eq!(lines(&p, "T-7"), vec![("BANK-A".into(), -70), (OUTSIDE.into(), 70)]);
        // 부채상환으로 잡힌 이자, 손익 밖 미수는 보류 계정
        assert_eq!(lines(&p, "T-10"), vec![("BANK-B".into(), -90), ("DEBT.MIGRATE.HOLD".into(), 90)]);
        assert_eq!(lines(&p, "T-11"), vec![(RECEIVABLE.into(), 200), ("EQ.MIGRATE.HOLD".into(), -200)]);
        assert_eq!(lines(&p, "T-12"), vec![("BANK-A".into(), 200), (RECEIVABLE.into(), -200)]);
        assert_eq!(p.held, vec!["T-10", "T-11"]);
        // 사업 후보는 주체 없이 검토 필요
        let t9 = txn(&p, "T-9");
        assert_eq!(text(t9, "review"), Some("needs_review"));
        assert_eq!(text(t9, "memo"), Some("[사업 후보] 메모, 쉼표"));
        assert_eq!((p.txns, p.pairs, p.duplicates, p.shifted), (10, 1, 1, 1));
        for key in ["T-1", "T-2", "T-3", "T-4", "T-5", "T-7", "T-9", "T-10", "T-11", "T-12"] {
            assert_eq!(lines(&p, key).iter().map(|l| l.1).sum::<i64>(), 0, "{key}");
        }
        // 옛 줄은 모두 남고, 짝 이체의 둘째 줄은 첫 줄의 거래를, 중복 줄은 거래가 없다
        let Value::List(legacy) = &p.body["legacy"] else { panic!() };
        assert_eq!(legacy.len(), 12);
        let key = |id: &str| get(legacy.iter().find(|l| text(l, "legacy_id") == Some(id)).unwrap(), "key").cloned();
        assert_eq!(key("T-6"), Some(Value::str("T-5")));
        assert_eq!(key("T-8"), Some(Value::Null));
    }

    #[test]
    fn same_money_folds_the_debit_card_into_its_bank() {
        let p = plan(&[("CARD-CHK", "BANK-A")]);
        assert_eq!(lines(&p, "T-9"), vec![("BANK-A".into(), -300), ("EXP.SAAS.X".into(), 300)]);
        let Value::List(accts) = &p.body["accounts"] else { panic!() };
        assert!(!accts.iter().any(|a| text(a, "code") == Some("CARD-CHK")));
    }

    #[test]
    fn refuses_what_it_cannot_place() {
        let rows =
            read_ledger(&ledger(&["T-1,2026-01-03,,2026-01,card_payment,-1,KRW,BANK-A,어디,XFER.CARDPAY.ZZ,a,b,household,confirmed,,c"]))
                .unwrap();
        let sheet = read_accounts(ACCOUNTS).unwrap();
        let e = build(&rows, &sheet, &BTreeMap::new(), sheet_totals(&rows), "x").err().unwrap();
        assert!(e.contains("카드를 하나로 정하지 못함"), "{e}");
        assert!(read_ledger(&ledger(&["T-1,2026-1-3,,,expense,-1,KRW,BANK-A,a,EXP.A,a,b,household,confirmed,,c"])).is_err());
        assert!(read_ledger(&ledger(&[ROWS[0], ROWS[0]])).unwrap_err().contains("겹침"));
    }
}
