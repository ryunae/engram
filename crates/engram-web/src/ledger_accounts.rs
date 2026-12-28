//! 회계 넷째 묶음(2026-12-29): 계정(`/ledger/accounts`). 옛 화면의 계정 화면과 첫 화면의 시작 세트를 옮겼다.
//!
//! 화면: 계정 추가(이름, 종류, 기관), 종류마다 계정(줄을 누르면 이름, 종류, 기관, 명의 고치기와 보관), 보관한 계정(보관 해제),
//! 개인/사업(목록과 추가). 보관하지 않은 계정이 하나도 없으면 맨 위에 시작 세트가 있다. 계정은 지우지 않는다(옛 화면과 같다).
//!
//! 읽기: `GET /ledger/accounts?archived=1`(보관한 것까지, 줄마다 쓰는 거래 줄 수 `lines`), `GET /ledger/entities`.
//! 쓰기(모두 사람만, 동작 표의 `ledger_account_*`, `ledger_entity_add`, `ledger_starter`)는 옛 화면과 같은 API 를 부른다.
//! - 계정 추가(`POST /ledger/accounts/add`): 칸 `name`, `type`, `institution` 을 `POST /ledger/account` 의 `new: true` 로.
//!   코드는 DB 가 종류 머리에 번호를 붙여 짓는다. 보관 안 한 같은 종류에 같은 이름이 있으면 account_taken.
//! - 계정 고치기(`POST /ledger/accounts/save`): 칸 `code`, `name`, `type`, `institution`, `holder`. 빈 기관, 명의는 비운다.
//!   거래 줄이 있는 계정은 화면이 종류 칸을 그리지 않고 지금 종류를 숨은 칸으로 보낸다. 그래도 바뀌면 DB 가 account_in_use 로 막는다.
//! - 보관, 보관 해제(`POST /ledger/accounts/keep`): 칸 `code`, `keep`(1 보관, 0 해제). 이름과 종류는 API 에서 다시 읽어 보낸다.
//! - 개인/사업 추가(`POST /ledger/entities/add`): 칸 `name`, `kind`(household, business). 코드는 종류 머리(home, biz)에 아직 안 쓴
//!   번호를 붙여 짓는다(API 의 entity_put 이 같은 코드를 덮어쓰므로 보관한 것까지 피한다). 보관 안 한 같은 이름이 있으면 거절.
//! - 시작 세트(`POST /ledger/accounts/starter`): 보관 안 한 계정이 없을 때만 [`STARTER`] 를 만든다. 같은 코드가 있으면(보관한 계정)
//!   건너뛴다. 개인/사업이 하나도 없으면 [`STARTER_ENTITY`] 도 만든다.
//!
//! API, DB 함수, 마이그레이션은 바꾸지 않았다. 개인/사업 고치기와 보관은 옛 화면에도 없어 넣지 않았다.

use engram_core::json::Value;

use crate::Web;
use crate::actions::find;
use crate::api::bearer;
use crate::doc::{Act, Doc, act_value, inline, opt_value};
use crate::guard::Caller;
use crate::ledger::{Choice, HOLD_SUFFIX, LedgerView, Page, items, n, s, truthy, won};
use crate::ledger_write::{Did, Fail, call, fail_of, field, fits};
use crate::role;
use crate::views::ledger::{self as vl, Ask};
use crate::words;

pub const ACCOUNTS: &str = "/ledger/accounts";

/// 이 묶음의 쓰기(동작 이름). `ledger_write` 가 이 이름이면 [`act`] 로 넘긴다.
pub const WRITES: [&str; 5] = ["ledger_account_add", "ledger_account_save", "ledger_account_keep", "ledger_entity_add", "ledger_starter"];

/// 시작 세트: 계정이 하나도 없는 장부에 한 번에 만드는 통장, 카드, 분류 `(코드, 이름, 종류)`. 옛 화면과 같은 값이다(사용자 12/6 확인).
pub const STARTER: [(&str, &str, &str); 13] = [
    ("AST.BANK", "통장", "asset"),
    ("AST.CASH", "현금", "asset"),
    ("LIA.CARD", "카드", "liability"),
    ("EXP.FOOD", "식비", "expense"),
    ("EXP.CAFE", "카페", "expense"),
    ("EXP.GOODS", "생활용품", "expense"),
    ("EXP.TRANSPORT", "교통", "expense"),
    ("EXP.HOUSING", "주거", "expense"),
    ("EXP.PHONE", "통신", "expense"),
    ("EXP.MEDICAL", "의료", "expense"),
    ("EXP.ETC", "기타 지출", "expense"),
    ("INC.SALARY", "급여", "income"),
    ("INC.ETC", "기타 수입", "income"),
];
/// 시작 세트의 개인/사업 하나. 개인/사업이 하나도 없을 때만 만든다.
pub const STARTER_ENTITY: (&str, &str, &str) = ("home", "개인", "household");

/// 계정 화면의 종류 차례(옛 화면과 같다: 자주 고치는 분류 먼저).
const KINDS: [(&str, &str); 5] = [
    ("expense", words::LG_TYPE_EXPENSE),
    ("income", words::LG_TYPE_INCOME),
    ("asset", words::LG_KIND_ASSET),
    ("liability", words::LG_KIND_LIABILITY),
    ("equity", words::LG_TYPE_EQUITY),
];

/// 개인/사업 종류(DB 값, 코드 머리, 이름). 추가 칸은 앞의 둘만 고른다(옛 화면과 같다).
const ENTITY_KINDS: [(&str, &str, &str); 3] =
    [("household", "home", words::LG_ENT_HOME), ("business", "biz", words::LG_ENT_BIZ), ("spouse_business", "", words::LG_ENT_SPOUSE)];

const NAME_MAX: usize = 80;
const INSTITUTION_MAX: usize = 80;
const HOLDER_MAX: usize = 40;
const ENTITY_NAME_MAX: usize = 40;
const CODE_MAX: usize = 64;

/// 계정 화면.
#[derive(Clone, Debug, Default)]
pub struct Accounts {
    /// 보관 안 한 계정이 없을 때만: 시작 세트 만들기.
    pub starter: Option<Act>,
    /// 계정 추가(칸 `name`, `type`, `institution`).
    pub add: Option<Act>,
    /// 종류 고르기 칸.
    pub kinds: Vec<Choice>,
    /// 종류마다 보관 안 한 계정(빈 종류는 없다).
    pub groups: Vec<AccGroup>,
    /// 보관한 계정.
    pub kept: Vec<AccRow>,
    /// 보관 안 한 개인/사업.
    pub ents: Vec<EntRow>,
    /// 개인/사업 추가(칸 `name`, `kind`).
    pub ent_add: Option<Act>,
    /// 개인/사업 종류 고르기 칸(개인, 사업).
    pub ent_kinds: Vec<Choice>,
}

#[derive(Clone, Debug)]
pub struct AccGroup {
    pub kind: &'static str,
    pub title: &'static str,
    pub rows: Vec<AccRow>,
}

/// 계정 하나.
#[derive(Clone, Debug)]
pub struct AccRow {
    pub code: String,
    pub name: String,
    /// `asset`, `liability`, `equity`, `income`, `expense`.
    pub kind: String,
    pub institution: String,
    pub holder: String,
    /// 이 계정을 쓰는 거래 줄 수. 0 보다 크면 종류를 바꾸지 못한다.
    pub uses: i128,
    /// 부가세 계정 역할(`input`, `output`, 빈 값).
    pub vat: String,
    /// 이관 보류 계정(고치지 않고 거래 고치기로 다른 계정으로 옮긴다).
    pub held: bool,
    pub off: bool,
    /// 고치기(칸 `code` 숨김, `name`, `type`, `institution`, `holder`).
    pub save: Option<Act>,
    /// 보관이나 보관 해제(칸 `code`, `keep` 숨김).
    pub keep: Option<Act>,
}

impl AccRow {
    /// 둘째 줄: 기관, 명의, 쓴 횟수, 부가세 역할, 보류.
    pub fn meta(&self) -> Vec<String> {
        let mut m: Vec<String> = [&self.institution, &self.holder].into_iter().filter(|x| !x.is_empty()).cloned().collect();
        m.push(if self.uses > 0 { words::lg_uses(&won(self.uses)) } else { words::LG_UNUSED.to_owned() });
        match self.vat.as_str() {
            "input" => m.push(words::LG_VAT_IN.to_owned()),
            "output" => m.push(words::LG_VAT_OUT.to_owned()),
            _ => {}
        }
        m
    }
}

/// 개인/사업 하나.
#[derive(Clone, Debug)]
pub struct EntRow {
    pub code: String,
    pub name: String,
    pub kind: String,
    pub kind_name: &'static str,
}

fn live(a: &Value) -> bool {
    !truthy(a, "archived")
}

fn ent_kind_name(kind: &str) -> &'static str {
    ENTITY_KINDS.iter().find(|(k, _, _)| *k == kind).map_or(words::LG_NONE, |(_, _, t)| t)
}

fn acc_row(a: &Value) -> AccRow {
    let code = s(a, "code").to_owned();
    let off = !live(a);
    let held = code.ends_with(HOLD_SUFFIX);
    // 보류 계정은 고치지 않는다(옛 화면은 이름을 고칠 수 있었지만 가져오기가 그 이름을 본다)
    let save = (!held).then(|| Act::new(find("ledger_account_save"), &[], true).map(|x| x.with("code", Some(code.clone())))).flatten();
    let keep = (!held)
        .then(|| {
            Act::new(find("ledger_account_keep"), &[], false)
                .map(|x| x.named(if off { words::LG_ACT_UNKEEP } else { words::LG_ACT_KEEP }))
                .map(|x| x.with("code", Some(code.clone())).with("keep", Some(if off { "0" } else { "1" }.to_owned())))
        })
        .flatten();
    AccRow {
        name: if s(a, "name").is_empty() { code.clone() } else { s(a, "name").to_owned() },
        kind: s(a, "type").to_owned(),
        institution: s(a, "institution").trim().to_owned(),
        holder: s(a, "holder").trim().to_owned(),
        uses: n(a, "lines"),
        vat: s(a, "vat").to_owned(),
        held,
        off,
        save,
        keep,
        code,
    }
}

pub fn accounts_view(accounts: &Value, entities: &Value) -> Accounts {
    let all: Vec<&Value> = items(accounts).iter().filter(|a| !s(a, "code").is_empty()).collect();
    let mut out = Accounts {
        add: Act::new(find("ledger_account_add"), &[], true).map(crate::once::keyed),
        kinds: vec![Choice { label: "", opts: KINDS.iter().map(|(k, t)| ((*k).to_owned(), (*t).to_owned())).collect() }],
        ent_add: Act::new(find("ledger_entity_add"), &[], true).map(crate::once::keyed),
        ent_kinds: vec![Choice { label: "", opts: ENTITY_KINDS[..2].iter().map(|(k, _, t)| ((*k).to_owned(), (*t).to_owned())).collect() }],
        ..Accounts::default()
    };
    if !all.iter().any(|a| live(a)) {
        out.starter = Act::new(find("ledger_starter"), &[], true).map(crate::once::keyed);
    }
    for (kind, title) in KINDS {
        let rows: Vec<AccRow> = all.iter().filter(|a| live(a) && s(a, "type") == kind).map(|a| acc_row(a)).collect();
        if !rows.is_empty() {
            out.groups.push(AccGroup { kind, title, rows });
        }
    }
    out.kept = all.iter().filter(|a| !live(a)).map(|a| acc_row(a)).collect();
    out.ents = items(entities)
        .iter()
        .filter(|e| live(e) && !s(e, "code").is_empty())
        .map(|e| EntRow {
            code: s(e, "code").to_owned(),
            name: s(e, "name").to_owned(),
            kind: s(e, "kind").to_owned(),
            kind_name: ent_kind_name(s(e, "kind")),
        })
        .collect();
    out
}

pub async fn accounts(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    if let Some(d) = vl::refused(web, who) {
        return d;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (accounts, entities) =
        tokio::join!(web.api.get(b.clone(), format!("{ACCOUNTS}?archived=1")), web.api.get(b, "/ledger/entities".to_owned()),);
    let (accounts, entities) = match (accounts, entities) {
        (Ok(a), Ok(e)) => (a, e),
        (Err(e), _) | (_, Err(e)) => return vl::api_failed(&e),
    };
    let v = accounts_view(&accounts, &entities);
    let view = LedgerView { nav: vl::nav(ACCOUNTS, None), old: vl::old_links(web), page: Page::Accounts(Box::new(v)) };
    vl::page(who, ACCOUNTS.to_owned(), words::LG_ACCOUNTS_TITLE, view, ask)
}

// --- .json, .md ---

fn row_json(r: &AccRow) -> Value {
    Value::dict([
        ("role", Value::str(role::LEDGER_ACCOUNT)),
        ("code", Value::str(&r.code)),
        ("name", Value::str(&r.name)),
        ("type", Value::str(&r.kind)),
        ("institution", opt_value(Some(r.institution.as_str()).filter(|x| !x.is_empty()))),
        ("holder", opt_value(Some(r.holder.as_str()).filter(|x| !x.is_empty()))),
        ("uses", Value::int(r.uses)),
        ("vat", opt_value(Some(r.vat.as_str()).filter(|x| !x.is_empty()))),
        ("held", Value::Bool(r.held)),
        ("archived", Value::Bool(r.off)),
        ("actions", Value::List([&r.save, &r.keep].into_iter().flatten().map(act_value).collect())),
    ])
}

fn choices(c: &[Choice]) -> Value {
    Value::List(c.iter().flat_map(|g| &g.opts).map(|(v, t)| Value::dict([("value", Value::str(v)), ("text", Value::str(t))])).collect())
}

pub fn to_json(a: &Accounts) -> Value {
    let act = |x: &Option<Act>| x.as_ref().map_or(Value::Null, act_value);
    Value::dict([
        ("starter", act(&a.starter)),
        ("starter_names", Value::List(STARTER.iter().map(|(_, t, _)| Value::str(*t)).collect())),
        ("add", act(&a.add)),
        ("types", choices(&a.kinds)),
        (
            "groups",
            Value::List(
                a.groups
                    .iter()
                    .map(|g| {
                        Value::dict([
                            ("type", Value::str(g.kind)),
                            ("title", Value::str(g.title)),
                            ("accounts", Value::List(g.rows.iter().map(row_json).collect())),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("archived", Value::List(a.kept.iter().map(row_json).collect())),
        (
            "entities",
            Value::List(
                a.ents
                    .iter()
                    .map(|e| {
                        Value::dict([
                            ("role", Value::str(role::LEDGER_ENTITY)),
                            ("code", Value::str(&e.code)),
                            ("name", Value::str(&e.name)),
                            ("kind", Value::str(&e.kind)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("entity_add", act(&a.ent_add)),
        ("entity_kinds", choices(&a.ent_kinds)),
    ])
}

fn row_md(out: &mut String, r: &AccRow) {
    out.push_str(&format!("- {} | {} | {}\n", inline(&r.name), inline(&r.meta().join(" | ")), r.code));
    for a in [&r.save, &r.keep].into_iter().flatten() {
        out.push_str("  ");
        out.push_str(&crate::doc::act_line(a));
    }
}

pub fn to_md(out: &mut String, a: &Accounts) {
    if let Some(s) = &a.starter {
        out.push_str(&format!("## {}\n\n{}\n\n", words::LG_STARTER, words::lg_starter_note(&starter_names())));
        out.push_str(&crate::doc::act_line(s));
        out.push('\n');
    }
    if let Some(add) = &a.add {
        out.push_str(&format!("## {}\n\n", words::LG_ACCOUNT_ADD));
        let kinds: Vec<String> = a.kinds.iter().flat_map(|g| &g.opts).map(|(v, t)| format!("{v} ({t})")).collect();
        out.push_str(&format!("- {}: {}\n", words::LG_F_KIND, kinds.join(", ")));
        out.push_str(&crate::doc::act_line(add));
        out.push('\n');
    }
    if a.groups.is_empty() && a.kept.is_empty() {
        out.push_str(&format!("{}\n\n", words::LG_ACCOUNTS_EMPTY));
    }
    for g in &a.groups {
        out.push_str(&format!("## {} {}\n\n", g.title, g.rows.len()));
        for r in &g.rows {
            row_md(out, r);
        }
        out.push('\n');
    }
    if !a.kept.is_empty() {
        out.push_str(&format!("## {} {}\n\n", words::LG_KEPT, a.kept.len()));
        for r in &a.kept {
            row_md(out, r);
        }
        out.push('\n');
    }
    out.push_str(&format!("## {}\n\n", words::LG_ENTITIES));
    if a.ents.is_empty() {
        out.push_str(&format!("{}\n\n", words::LG_ENTITIES_EMPTY));
    }
    for e in &a.ents {
        out.push_str(&format!("- {} | {} | {}\n", inline(&e.name), e.kind_name, e.code));
    }
    if let Some(add) = &a.ent_add {
        out.push('\n');
        out.push_str(&crate::doc::act_line(add));
    }
    out.push('\n');
}

/// 시작 세트가 만드는 이름들(쉼표로 이음).
pub fn starter_names() -> String {
    STARTER.iter().map(|(_, t, _)| *t).collect::<Vec<_>>().join(", ")
}

/// 이 화면의 동작들(.json 의 `actions`).
pub fn acts(a: &Accounts) -> Vec<&Act> {
    let mut out: Vec<&Act> = [&a.starter, &a.add, &a.ent_add].into_iter().flatten().collect();
    for r in a.groups.iter().flat_map(|g| &g.rows).chain(&a.kept) {
        out.extend([&r.save, &r.keep].into_iter().flatten());
    }
    out
}

// --- 쓰기 ---

fn name_of(form: &[(String, String)], max: usize) -> Result<String, Fail> {
    let v = field(form, "name").unwrap_or("");
    if v.is_empty() {
        return Err((400, "ledger_need_name"));
    }
    if !fits(v, max) {
        return Err((400, "ledger_invalid"));
    }
    Ok(v.to_owned())
}

fn kind_of(form: &[(String, String)]) -> Result<&'static str, Fail> {
    let v = field(form, "type").unwrap_or("");
    KINDS.iter().map(|(k, _)| *k).find(|k| *k == v).ok_or((400, "ledger_bad_type"))
}

/// 빈 값은 null(API 가 비운다), 길면 거절.
fn text_of(form: &[(String, String)], k: &str, max: usize) -> Result<Value, Fail> {
    match field(form, k).unwrap_or("") {
        "" => Ok(Value::Null),
        v if fits(v, max) => Ok(Value::str(v)),
        _ => Err((400, "ledger_invalid")),
    }
}

fn code_in(form: &[(String, String)]) -> Result<&str, Fail> {
    let v = field(form, "code").filter(|v| !v.is_empty()).ok_or((400, "bad_form"))?;
    if !fits(v, CODE_MAX) || v.ends_with(HOLD_SUFFIX) {
        return Err((400, "ledger_invalid"));
    }
    Ok(v)
}

fn body(pairs: Vec<(&str, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn done(code: &'static str, n: usize, out: Value) -> Did {
    Did { code, n, run: None, out, goto: None }
}

/// API 의 「이미 있음」을 넘기는 시작 세트용 부르기.
async fn put_new(web: &Web, b: Option<String>, v: Value) -> Result<bool, Fail> {
    match web.api.send(b, "POST", "/ledger/account", &v).await {
        Ok(_) => Ok(true),
        Err(crate::api::ApiFail::Refused(_, w)) if w == "account_taken" => Ok(false),
        Err(e) => Err(fail_of(e)),
    }
}

/// 이 묶음의 쓰기 하나. `owner` 는 주인 이름표(`actor`), `b` 는 주인 토큰이다.
pub(crate) async fn act(web: &Web, b: Option<String>, owner: Value, name: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    match name {
        "ledger_account_add" => {
            let p = vec![
                ("new", Value::Bool(true)),
                ("name", Value::Str(name_of(form, NAME_MAX)?)),
                ("type", Value::str(kind_of(form)?)),
                ("institution", text_of(form, "institution", INSTITUTION_MAX)?),
                ("actor", owner),
            ];
            Ok(done("ledger_account_added", 0, call(web, b, "/ledger/account", body(p)).await?))
        }
        "ledger_account_save" => {
            let p = vec![
                ("code", Value::str(code_in(form)?)),
                ("name", Value::Str(name_of(form, NAME_MAX)?)),
                ("type", Value::str(kind_of(form)?)),
                ("institution", text_of(form, "institution", INSTITUTION_MAX)?),
                ("holder", text_of(form, "holder", HOLDER_MAX)?),
                ("actor", owner),
            ];
            Ok(done("ledger_account_saved", 0, call(web, b, "/ledger/account", body(p)).await?))
        }
        "ledger_account_keep" => {
            let code = code_in(form)?;
            let keep = match field(form, "keep") {
                Some("1") => true,
                Some("0") => false,
                _ => return Err((400, "bad_form")),
            };
            // 이름과 종류는 지금 장부에서 다시 읽는다(화면이 오래됐어도 이름을 되돌리지 않게)
            let all = web.api.get(b.clone(), format!("{ACCOUNTS}?archived=1")).await.map_err(fail_of)?;
            let a = items(&all).iter().find(|a| s(a, "code") == code).ok_or((404, "ledger_not_found"))?;
            let p = vec![
                ("code", Value::str(code)),
                ("name", Value::str(s(a, "name"))),
                ("type", Value::str(s(a, "type"))),
                ("archived", Value::Bool(keep)),
                ("actor", owner),
            ];
            let out = call(web, b, "/ledger/account", body(p)).await?;
            Ok(done(if keep { "ledger_account_kept" } else { "ledger_account_back" }, 0, out))
        }
        "ledger_entity_add" => {
            let name = name_of(form, ENTITY_NAME_MAX)?;
            let k = field(form, "kind").unwrap_or("");
            let (kind, head, _) = ENTITY_KINDS[..2].iter().find(|(x, _, _)| *x == k).ok_or((400, "ledger_bad_type"))?;
            let all = web.api.get(b.clone(), "/ledger/entities".to_owned()).await.map_err(fail_of)?;
            if items(&all).iter().any(|e| live(e) && s(e, "name").to_lowercase() == name.to_lowercase()) {
                return Err((409, "ledger_entity_taken"));
            }
            let taken: Vec<&str> = items(&all).iter().map(|e| s(e, "code")).collect();
            let code = (1..)
                .map(|i| if i == 1 { (*head).to_owned() } else { format!("{head}{i}") })
                .find(|c| !taken.contains(&c.as_str()))
                .unwrap_or_default();
            let p = vec![("code", Value::Str(code)), ("name", Value::Str(name)), ("kind", Value::str(*kind)), ("actor", owner)];
            Ok(done("ledger_entity_added", 0, call(web, b, "/ledger/entity", body(p)).await?))
        }
        "ledger_starter" => {
            let all = web.api.get(b.clone(), format!("{ACCOUNTS}?archived=1")).await.map_err(fail_of)?;
            if items(&all).iter().any(live) {
                return Err((409, "ledger_started"));
            }
            let mut made = 0;
            for (code, name, kind) in STARTER {
                let p = vec![
                    ("new", Value::Bool(true)),
                    ("code", Value::str(code)),
                    ("name", Value::str(name)),
                    ("type", Value::str(kind)),
                    ("actor", owner.clone()),
                ];
                if put_new(web, b.clone(), body(p)).await? {
                    made += 1;
                }
            }
            let ents = web.api.get(b.clone(), "/ledger/entities".to_owned()).await.map_err(fail_of)?;
            if items(&ents).is_empty() {
                let (code, name, kind) = STARTER_ENTITY;
                let p = vec![("code", Value::str(code)), ("name", Value::str(name)), ("kind", Value::str(kind)), ("actor", owner)];
                call(web, b, "/ledger/entity", body(p)).await?;
            }
            Ok(done("ledger_started_set", made, Value::dict([("made", Value::int(made as i128))])))
        }
        _ => Err((501, "not_built")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(s: &str) -> Value {
        engram_core::json::loads(s).unwrap()
    }

    #[test]
    fn accounts_group_by_kind_and_keep_archived_apart() {
        let accounts = j(r#"[
            {"code": "AST.BANK", "name": "통장", "type": "asset", "archived": false, "lines": 4, "institution": "예시 은행", "holder": null, "vat": null},
            {"code": "EXP.FOOD", "name": "식비", "type": "expense", "archived": false, "lines": 0},
            {"code": "EXP.OLD", "name": "옛 분류", "type": "expense", "archived": true, "lines": 2},
            {"code": "LIA.VAT", "name": "부가세", "type": "liability", "archived": false, "lines": 1, "vat": "output"},
            {"code": "EXP.X.MIGRATE.HOLD", "name": "이관 보류", "type": "expense", "archived": false, "lines": 9}
        ]"#);
        let ents = j(r#"[{"code": "home", "name": "개인", "kind": "household", "archived": false},
                         {"code": "old", "name": "접은 가게", "kind": "business", "archived": true}]"#);
        let v = accounts_view(&accounts, &ents);
        assert!(v.starter.is_none(), "계정이 있으면 시작 세트가 없다");
        let kinds: Vec<&str> = v.groups.iter().map(|g| g.kind).collect();
        assert_eq!(kinds, ["expense", "asset", "liability"]);
        assert_eq!(v.groups[0].rows.len(), 2);
        assert_eq!(v.kept.len(), 1);
        assert!(v.kept[0].keep.as_ref().is_some_and(|k| k.fields.contains(&("keep", "0".to_owned()))));
        let bank = &v.groups[1].rows[0];
        assert_eq!(bank.meta(), ["예시 은행", "사용 4회"]);
        assert!(bank.keep.as_ref().is_some_and(|k| k.fields.contains(&("keep", "1".to_owned()))));
        let held = v.groups[0].rows.iter().find(|r| r.held).unwrap();
        assert!(held.save.is_none() && held.keep.is_none(), "이관 보류 계정은 고치지 않는다");
        assert_eq!(v.groups[2].rows[0].meta(), ["사용 1회", words::LG_VAT_OUT]);
        assert_eq!(v.ents.len(), 1, "보관한 개인/사업은 빼고 보인다");
        let empty = accounts_view(&j(r#"[{"code": "EXP.OLD", "name": "옛", "type": "expense", "archived": true}]"#), &j("[]"));
        assert!(empty.starter.is_some() && empty.groups.is_empty() && empty.kept.len() == 1);
    }

    #[test]
    fn form_values_are_checked() {
        let f = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect::<Vec<_>>();
        assert_eq!(name_of(&f(&[("name", "  ")]), NAME_MAX), Err((400, "ledger_need_name")));
        assert_eq!(name_of(&f(&[("name", " 반려견 ")]), NAME_MAX), Ok("반려견".to_owned()));
        assert_eq!(name_of(&f(&[("name", &"가".repeat(41))]), ENTITY_NAME_MAX), Err((400, "ledger_invalid")));
        assert_eq!(kind_of(&f(&[("type", "expense")])), Ok("expense"));
        assert_eq!(kind_of(&f(&[("type", "cash")])), Err((400, "ledger_bad_type")));
        assert_eq!(text_of(&f(&[("holder", "")]), "holder", HOLDER_MAX), Ok(Value::Null));
        assert_eq!(code_in(&f(&[("code", "EXP.A.MIGRATE.HOLD")])), Err((400, "ledger_invalid")));
        assert_eq!(code_in(&f(&[])), Err((400, "bad_form")));
        assert_eq!(starter_names().split(", ").count(), STARTER.len());
    }
}
