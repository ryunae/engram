//! 장부(`/ledger`, 모듈 `ledger`, 마이그레이션 082). 관리용 가계부 + 사업 손익. 저장은 복식, 입력은 가계부처럼.
//!
//! 읽기와 봇 쓰기(초안·영수증)는 `ledger` 범위, 확정·잠금·계정 고치기·받은 내역 정하기는 `ledger_owner` 범위,
//! void·잠금 풀기·이관처럼 되돌리기 어려운 것은 `owner` 범위다(`module::Ledger`).
//! 받은 내역 넣기(`POST /ledger/inbox`)만 `ledger_inbox` 범위다. 그 토큰은 장부를 읽지 못하고, 받은 내역은 소유자와 ledger_owner 봇만 본다.
//! 범위는 `http::serve` 가 토큰으로 이미 봤다. owner 쓰기는 여기서 한 번 더 소유자 이름표인지 보고(`App::owner`),
//! ledger_owner 쓰기는 소유자가 정해져 있는지만 본다(`App::keeper`). 기록에는 쓴 봇의 이름표가 남는다.
//! 일은 스키마 `ledger` 의 함수가 하고, 줄 합 0·잠긴 달·확정 거래 고치기는 DB 트리거가 지킨다.

use engram_core::json::Value;
use engram_core::pg::{lit_bool, lit_opt, lit_str};

use crate::App;
use crate::args::{first, iso_date, jsonb, need_id, need_int, need_limit, need_str, opt_str};
use crate::fail::{D, Q, R, bad};

const STATES: [&str; 3] = ["draft", "posted", "void"];
/// 한 번에 확정할 수 있는 초안 수. DB 도 같은 수에서 거절한다.
const POST_TOP: usize = 500;
/// 받은 내역 한 번에 넣을 수 있는 줄 수. DB 도 같은 수에서 거절한다.
const INBOX_TOP: usize = 200;
/// 월별 손익 한 번에 볼 수 있는 달 수.
const PNL_MONTHS: i32 = 24;

/// `YYYY-MM` 이면 그 달 1일.
fn month(s: &str) -> Option<String> {
    let day = format!("{s}-01");
    iso_date(&day).map(|_| day)
}

fn need_month(v: Option<&str>, key: &str) -> R<String> {
    v.and_then(month).ok_or_else(|| bad(format!("{key} 는 YYYY-MM")))
}

fn need_day<'a>(v: Option<&'a str>, key: &str) -> R<&'a str> {
    v.filter(|s| iso_date(s).is_some()).ok_or_else(|| bad(format!("{key} 는 YYYY-MM-DD")))
}

/// 두 `YYYY-MM-01` 사이 달 수(둘 다 넣어 센다).
fn months_between(from: &str, to: &str) -> i32 {
    let ym = |s: &str| s[..4].parse::<i32>().unwrap_or(0) * 12 + s[5..7].parse::<i32>().unwrap_or(0);
    ym(to) - ym(from) + 1
}

/// 보고서의 주체 거름(`entity`). 없으면 모두. 코드 꼴만 보고, 있는지는 DB 가 본다.
fn entity(q: &Q) -> R<Option<&str>> {
    match first(q, "entity") {
        None | Some("") => Ok(None),
        Some(e) if e.len() <= 32 && e.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') => Ok(Some(e)),
        Some(_) => Err(bad("entity 는 주체 코드")),
    }
}

/// 사유 글. 앞뒤 빈칸을 빼고 1~200자.
fn need_text<'a>(d: &'a D, k: &str) -> R<&'a str> {
    let s = need_str(d, k)?.trim();
    if s.is_empty() || s.chars().count() > 200 {
        return Err(bad(format!("{k} 는 1~200자")));
    }
    Ok(s)
}

/// 받은 내역을 고르는 본문: `rows` 가 1~500줄인지 보고 actor 를 뺀다.
fn rows_body(d: &D) -> R<D> {
    match d.get("rows") {
        Some(Value::List(x)) if (1..=POST_TOP).contains(&x.len()) => {}
        _ => return Err(bad(format!("rows 는 1~{POST_TOP}줄"))),
    }
    let mut p = d.clone();
    p.shift_remove("actor");
    Ok(p)
}

impl App {
    pub async fn ledger_txns(&self, q: &Q) -> R {
        let m = first(q, "month").map(|m| need_month(Some(m), "month")).transpose()?;
        let state = first(q, "state");
        if state.is_some_and(|s| !STATES.contains(&s)) {
            return Err(bad("state 는 draft, posted, void"));
        }
        let waiting = first(q, "waiting") == Some("1");
        let limit = need_limit(q, 100, 1000, "limit")?;
        self.sj(&format!(
            "select ledger.txn_list({}::date, {}, {}, {}, {limit})",
            lit_opt(m.as_deref()),
            lit_opt(state),
            lit_opt(first(q, "account")),
            lit_bool(waiting)
        ))
        .await
    }

    /// 거래 찾기. `q`(거래처·메모·계정 이름, 숫자만이면 금액도), `from`·`to`(날짜), `account`(계정 코드),
    /// `min`·`max`(금액, 원), `state`, `limit`(기본 200, 최대 1000). 거름이 하나도 없으면 400. 답은 `{rows, more}`.
    pub async fn ledger_find(&self, q: &Q) -> R {
        let text = first(q, "q").map(str::trim).filter(|s| !s.is_empty());
        if text.is_some_and(|s| s.chars().count() > 100) {
            return Err(bad("q 는 100자까지"));
        }
        let day = |k: &str| match first(q, k).filter(|s| !s.is_empty()) {
            None => Ok(None),
            some => need_day(some, k).map(Some),
        };
        let (from, to) = (day("from")?, day("to")?);
        if let (Some(f), Some(t)) = (from, to)
            && f > t
        {
            return Err(bad("from 이 to 보다 늦음"));
        }
        let won = |k: &str| -> R<Option<i64>> {
            match first(q, k).map(|s| s.trim().replace(',', "")).filter(|s| !s.is_empty()) {
                None => Ok(None),
                Some(s) => s
                    .parse::<i64>()
                    .ok()
                    .filter(|n| (0..=100_000_000_000_000).contains(n))
                    .map(Some)
                    .ok_or_else(|| bad(format!("{k} 는 0 이상 금액"))),
            }
        };
        let (min, max) = (won("min")?, won("max")?);
        if let (Some(a), Some(b)) = (min, max)
            && a > b
        {
            return Err(bad("min 이 max 보다 큼"));
        }
        let account = first(q, "account").filter(|s| !s.is_empty());
        let state = first(q, "state").filter(|s| !s.is_empty());
        if state.is_some_and(|s| !STATES.contains(&s)) {
            return Err(bad("state 는 draft, posted, void"));
        }
        if text.is_none() && from.is_none() && to.is_none() && account.is_none() && min.is_none() && max.is_none() && state.is_none() {
            return Err(bad("찾을 거름이 없음(q, from, to, account, min, max, state)"));
        }
        let limit = need_limit(q, 200, 1000, "limit")?;
        let n = |v: Option<i64>| v.map_or("null".to_owned(), |n| n.to_string());
        self.sj(&format!(
            "select ledger.txn_find({}, {}::date, {}::date, {}, {}, {}, {}, {limit})",
            lit_opt(text),
            lit_opt(from),
            lit_opt(to),
            lit_opt(account),
            n(min),
            n(max),
            lit_opt(state)
        ))
        .await
    }

    pub async fn ledger_txn(&self, q: &Q) -> R {
        let out = self.sj(&format!("select coalesce(ledger.txn_get({}), 'null'::jsonb)", need_id(q)?)).await?;
        if out == Value::Null { Err(crate::fail::reject("not_found")) } else { Ok(out) }
    }

    pub async fn ledger_accounts(&self, q: &Q) -> R {
        self.sj(&format!("select ledger.account_list({})", lit_bool(first(q, "archived") == Some("1")))).await
    }

    pub async fn ledger_entities(&self, _q: &Q) -> R {
        self.sj("select ledger.entity_list()").await
    }

    pub async fn ledger_periods(&self, _q: &Q) -> R {
        self.sj("select ledger.period_list()").await
    }

    /// 그 달을 잠글 수 있는지와 막는 것들.
    pub async fn ledger_lock_check(&self, q: &Q) -> R {
        self.sj(&format!("select ledger.lock_check({}::date)", lit_str(&need_month(first(q, "month"), "month")?))).await
    }

    /// 합계잔액시산표. `from`·`to` 는 날짜.
    pub async fn ledger_trial(&self, q: &Q) -> R {
        let from = need_day(first(q, "from"), "from")?;
        let to = need_day(first(q, "to"), "to")?;
        if from > to {
            return Err(bad("from 이 to 보다 늦음"));
        }
        self.sj(&format!("select ledger.trial({}::date, {}::date)", lit_str(from), lit_str(to))).await
    }

    /// 월별 손익. `from`·`to` 는 `YYYY-MM`(둘 다 들어감, 최대 24달), `entity` 는 주체 코드(없으면 모두).
    pub async fn ledger_pnl(&self, q: &Q) -> R {
        let from = need_month(first(q, "from"), "from")?;
        let to = need_month(first(q, "to"), "to")?;
        let n = months_between(&from, &to);
        if !(1..=PNL_MONTHS).contains(&n) {
            return Err(bad(format!("from~to 는 1~{PNL_MONTHS}달")));
        }
        self.sj(&format!("select ledger.pnl_months({}::date, {}::date, {})", lit_str(&from), lit_str(&to), lit_opt(entity(q)?))).await
    }

    /// 프로젝트별(`by=project`)·거래처별(`by=counterparty`) 손익. `from`·`to` 는 날짜.
    pub async fn ledger_pnl_by(&self, q: &Q) -> R {
        let by = first(q, "by").filter(|b| matches!(*b, "project" | "counterparty")).ok_or_else(|| bad("by 는 project, counterparty"))?;
        let from = need_day(first(q, "from"), "from")?;
        let to = need_day(first(q, "to"), "to")?;
        if from > to {
            return Err(bad("from 이 to 보다 늦음"));
        }
        self.sj(&format!("select ledger.pnl_by({}, {}::date, {}::date, {})", lit_str(by), lit_str(from), lit_str(to), lit_opt(entity(q)?)))
            .await
    }

    /// 부가세 요약(참고용). `year` 는 네 자리 해.
    pub async fn ledger_vat(&self, q: &Q) -> R {
        let year = first(q, "year")
            .filter(|y| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|y| y.parse::<i32>().ok())
            .filter(|y| (2000..=2099).contains(y))
            .ok_or_else(|| bad("year 는 2000~2099"))?;
        self.sj(&format!("select ledger.vat_summary({year}, {})", lit_opt(entity(q)?))).await
    }

    /// 정합성 검사(매일 engram-restore-check 도 같은 함수를 부른다).
    pub async fn ledger_integrity(&self, _q: &Q) -> R {
        self.sj("select ledger.integrity()").await
    }

    /// 통장·카드마다 오늘 장부 잔액과 마지막 잔액 확인점.
    pub async fn ledger_balances(&self, _q: &Q) -> R {
        self.sj("select ledger.balance_list()").await
    }

    /// 검토 필요인 확정 거래를 거래처·방향·분류·주체로 묶은 것과 맞는 규칙(`ledger.review_groups`).
    pub async fn ledger_review_groups(&self, _q: &Q) -> R {
        self.sj("select ledger.review_groups()").await
    }

    /// 쓰는 거래처 규칙.
    pub async fn ledger_rules(&self, _q: &Q) -> R {
        self.sj("select ledger.rule_list()").await
    }

    /// 초안 하나. 본문 꼴은 `ledger.parse_lines`·`ledger.txn_fields` 가 본다(가계부식 또는 lines).
    pub async fn ledger_draft(&self, d: D) -> R {
        let w = self.writer(&d)?;
        self.sj(&format!("select ledger.draft({w}, {})", jsonb(&Value::Dict(d.clone())))).await
    }

    pub async fn ledger_draft_edit(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let (id, ev) = (need_int(&d, "id")?, need_int(&d, "expected_version")?);
        self.sj(&format!("select ledger.draft_edit({w}, {id}, {ev}, {})", jsonb(&Value::Dict(d.clone())))).await
    }

    pub async fn ledger_draft_discard(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let (id, ev) = (need_int(&d, "id")?, need_int(&d, "expected_version")?);
        self.sj(&format!("select ledger.discard({w}, {id}, {ev}, {})", lit_str(need_text(&d, "reason")?))).await
    }

    /// 초안 여러 개 확정. 하나라도 안 되면 하나도 확정하지 않는다.
    pub async fn ledger_post(&self, d: D) -> R {
        let w = self.keeper(&d)?;
        let Some(Value::List(ids)) = d.get("ids") else { return Err(bad("ids 가 없음")) };
        if ids.is_empty() || ids.len() > POST_TOP {
            return Err(bad(format!("ids 는 1~{POST_TOP}개")));
        }
        let mut nums = Vec::with_capacity(ids.len());
        for v in ids {
            match v {
                Value::Int(n) if !n.starts_with('-') && n != "0" && n.len() <= 18 => nums.push(n.clone()),
                _ => return Err(bad("ids 는 거래 번호 목록")),
            }
        }
        self.sj(&format!("select ledger.post({w}, array[{}]::bigint[])", nums.join(","))).await
    }

    pub async fn ledger_void(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let (id, ev) = (need_int(&d, "id")?, need_int(&d, "expected_version")?);
        self.sj(&format!("select ledger.void({w}, {id}, {ev}, {})", lit_str(need_text(&d, "reason")?))).await
    }

    pub async fn ledger_review(&self, d: D) -> R {
        let w = self.keeper(&d)?;
        let (id, ev) = (need_int(&d, "id")?, need_int(&d, "expected_version")?);
        let review = need_str(&d, "review")?;
        if !matches!(review, "confirmed" | "needs_review" | "unverified") {
            return Err(bad("review 는 confirmed, needs_review, unverified"));
        }
        self.sj(&format!("select ledger.review({w}, {id}, {ev}, {})", lit_str(review))).await
    }

    /// 영수증 붙이기. 이미 올린 파일(`file_id`)이나 파일 자체(`name`·`mime`·`hex`, `POST /file` 과 같은 꼴)를 받는다.
    /// 파일을 올리는 `POST /file` 은 write 범위라, ledger 범위 봇은 여기로 바로 올린다.
    pub async fn ledger_receipt(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let txn = need_int(&d, "txn_id")?;
        let file = match (d.get("file_id"), d.get("hex")) {
            (Some(_), None) => need_int(&d, "file_id")?.to_string(),
            (None, Some(_)) => {
                let name = need_str(&d, "name")?.trim();
                if name.is_empty() || name.chars().count() > crate::writes::FILE_NAME_CHARS {
                    return Err(bad("name 은 1~200자"));
                }
                let hex = need_str(&d, "hex")?;
                if hex.len() % 2 == 1 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
                    return Err(bad("hex 는 소문자 16진 글자"));
                }
                if hex.len() > 2 * crate::writes::FILE_BYTES {
                    return Err(bad("파일이 10MB 를 넘음"));
                }
                format!(
                    "(core.file_add({w}, {}, {}, {}) ->> 'id')::bigint",
                    lit_str(name),
                    lit_str(opt_str(&d, "mime")?.unwrap_or("")),
                    lit_str(hex)
                )
            }
            _ => return Err(bad("file_id 나 hex 중 하나")),
        };
        self.sj(&format!("select ledger.receipt_add({w}, {txn}, {file})")).await
    }

    pub async fn ledger_receipt_drop(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let (txn, file) = (need_int(&d, "txn_id")?, need_int(&d, "file_id")?);
        self.sj(&format!("select ledger.receipt_drop({w}, {txn}, {file})")).await
    }

    pub async fn ledger_account(&self, d: D) -> R {
        let w = self.keeper(&d)?;
        self.sj(&format!("select ledger.account_put({w}, {})", jsonb(&Value::Dict(d.clone())))).await
    }

    pub async fn ledger_entity(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let archived = match d.get("archived") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(bad("archived 는 true/false")),
        };
        self.sj(&format!(
            "select ledger.entity_put({w}, {}, {}, {}, {}, {})",
            lit_str(need_str(&d, "code")?),
            lit_str(need_str(&d, "name")?),
            lit_str(need_str(&d, "kind")?),
            lit_opt(opt_str(&d, "biz_reg_no")?),
            lit_bool(archived)
        ))
        .await
    }

    /// 잔액 확인점. `balance` 는 원 단위 정수(부채는 갚을 돈을 + 로).
    pub async fn ledger_balance(&self, d: D) -> R {
        let w = self.keeper(&d)?;
        let account = need_str(&d, "account")?;
        let as_of = need_day(opt_str(&d, "as_of")?, "as_of")?;
        let balance = match d.get("balance") {
            Some(Value::Int(n)) if n.trim_start_matches('-').len() <= 15 => n.clone(),
            _ => return Err(bad("balance 는 원 단위 정수")),
        };
        let source = opt_str(&d, "source")?;
        self.sj(&format!("select ledger.balance_put({w}, {}, {}::date, {balance}, {})", lit_str(account), lit_str(as_of), lit_opt(source)))
            .await
    }

    pub async fn ledger_lock(&self, d: D) -> R {
        let w = self.keeper(&d)?;
        let m = need_month(opt_str(&d, "month")?, "month")?;
        self.sj(&format!("select ledger.lock({w}, {}::date)", lit_str(&m))).await
    }

    pub async fn ledger_unlock(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let m = need_month(opt_str(&d, "month")?, "month")?;
        self.sj(&format!("select ledger.unlock({w}, {}::date, {})", lit_str(&m), lit_str(need_text(&d, "reason")?))).await
    }

    /// 확정 거래 고치기: 고친 거래를 새로 확정하고 원 거래를 void 한다(`ledger.redo`). 본문은 초안과 같은 꼴에 `id`·`expected_version`·`reason`.
    pub async fn ledger_redo(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let (id, ev) = (need_int(&d, "id")?, need_int(&d, "expected_version")?);
        let mut p = d.clone();
        for k in ["actor", "id", "expected_version"] {
            p.shift_remove(k);
        }
        self.sj(&format!("select ledger.redo({w}, {id}, {ev}, {})", jsonb(&Value::Dict(p)))).await
    }

    /// 기초 잔액 맞추기. `balance` 는 그날 끝 잔액(원, 부채는 갚을 돈을 +). 다르면 차이를 기초 잔액 거래로 확정한다(`ledger.opening`).
    pub async fn ledger_opening(&self, d: D) -> R {
        let w = self.keeper(&d)?;
        let account = need_str(&d, "account")?;
        let as_of = need_day(opt_str(&d, "as_of")?, "as_of")?;
        let balance = match d.get("balance") {
            Some(Value::Int(n)) if n.trim_start_matches('-').len() <= 15 => n.clone(),
            _ => return Err(bad("balance 는 원 단위 정수")),
        };
        self.sj(&format!("select ledger.opening({w}, {}, {}::date, {balance})", lit_str(account), lit_str(as_of))).await
    }

    /// 검토 묶음 한 번에 고치기: `items`([{id, version}] 1~500개)의 분류 계정·주체를 바꾸고 검토를 끝낸다(`ledger.reclass`).
    /// `pattern` 을 주면 같은 계정·주체를 거래처 규칙으로 남긴다.
    pub async fn ledger_reclass(&self, d: D) -> R {
        let w = self.keeper(&d)?;
        match d.get("items") {
            Some(Value::List(x)) if (1..=POST_TOP).contains(&x.len()) => {}
            _ => return Err(bad(format!("items 는 1~{POST_TOP}개"))),
        }
        let mut p = d.clone();
        p.shift_remove("actor");
        self.sj(&format!("select ledger.reclass({w}, {})", jsonb(&Value::Dict(p)))).await
    }

    /// 거래처 규칙 만들기·고치기·보관(`ledger.rule_put`). 본문 {pattern, side, account?, entity?, archived?}.
    pub async fn ledger_rule(&self, d: D) -> R {
        let w = self.keeper(&d)?;
        let mut p = d.clone();
        p.shift_remove("actor");
        self.sj(&format!("select ledger.rule_put({w}, {})", jsonb(&Value::Dict(p)))).await
    }

    /// 받은 내역 넣기(`ledger.inbox_put`). 본문 {items: [{date, amount, instrument, …}] 1~200줄}. 장부 내용은 돌려주지 않는다.
    /// 바깥 문 이름표(`outside_actor`: 인터넷 MCP 문에 붙은 앱)가 넣은 줄은 door 표시가 붙어 자동 확정에 들지 않는다.
    /// door 는 본문이 아니라 이름표로 정한다(봇이 보낸 door 칸은 버린다). 회계를 옮겼으면(`[registro]`) 그쪽으로 넘긴다.
    pub async fn ledger_inbox_put(&self, d: D) -> R {
        let w = self.writer(&d)?;
        match d.get("items") {
            Some(Value::List(x)) if (1..=INBOX_TOP).contains(&x.len()) => {}
            _ => return Err(bad(format!("items 는 1~{INBOX_TOP}줄"))),
        }
        let actor = self.actor(&d)?;
        let door = self.outside_actor(actor);
        let mut p = d.clone();
        p.shift_remove("actor");
        p.insert("door".to_owned(), Value::Bool(door));
        if crate::registro::moved(&self.raw) {
            return self.inbox_relay(actor, p).await;
        }
        self.sj(&format!("select ledger.inbox_put({w}, {})", jsonb(&Value::Dict(p)))).await
    }

    /// 아직 정하지 않은 받은 내역과 분류 제안·장부에 있을 수 있는 거래(`ledger.inbox_list`). `limit` 기본 500, 최대 2000.
    pub async fn ledger_inbox(&self, q: &Q) -> R {
        let limit = need_limit(q, 500, 2000, "limit")?;
        self.sj(&format!("select ledger.inbox_list({limit})")).await
    }

    /// 받은 내역 확정(`ledger.inbox_accept`). 본문 {rows: [{import_id, row_no}], category?, entity?, pattern?}.
    pub async fn ledger_inbox_accept(&self, d: D) -> R {
        let w = self.keeper(&d)?;
        let p = rows_body(&d)?;
        self.sj(&format!("select ledger.inbox_accept({w}, {})", jsonb(&Value::Dict(p)))).await
    }

    /// 받은 내역을 거래로 만들지 않고 닫기(`ledger.inbox_skip`). 본문 {rows, as: matched|ignored, txn?, reason?}.
    pub async fn ledger_inbox_skip(&self, d: D) -> R {
        let w = self.keeper(&d)?;
        let p = rows_body(&d)?;
        self.sj(&format!("select ledger.inbox_skip({w}, {})", jsonb(&Value::Dict(p)))).await
    }

    /// 받은 내역 자동 확정(`ledger.inbox_auto`). 본문 {expect}: 화면이 보여 준 자동 확정 건수. 수가 바뀌었으면 409.
    pub async fn ledger_inbox_auto(&self, d: D) -> R {
        self.ledger_owner_call("inbox_auto", d, true).await
    }

    /// 자동 확정 묶음 취소(`ledger.run_undo`). 본문 {run, reason?}.
    pub async fn ledger_inbox_undo(&self, d: D) -> R {
        self.ledger_owner_call("run_undo", d, false).await
    }

    /// 봇 분류 이름을 계정에 잇기(`ledger.category_map_put`). 본문 {label, side, account(null 이면 지움), entity?}.
    pub async fn ledger_category_map(&self, d: D) -> R {
        self.ledger_owner_call("category_map_put", d, true).await
    }

    /// 소유자(keeper 가 참이면 ledger_owner 봇도)만 하는 장부 함수 `ledger.<f>(쓰는 이, 본문)` 부르기(본문에서 actor 는 뺀다).
    async fn ledger_owner_call(&self, f: &str, d: D, keeper: bool) -> R {
        let w = if keeper { self.keeper(&d)? } else { self.owner(&d)? };
        let mut p = d.clone();
        p.shift_remove("actor");
        self.sj(&format!("select ledger.{f}({w}, {})", jsonb(&Value::Dict(p)))).await
    }

    /// 결제수단 이름을 통장·카드 계정에 잇기(`ledger.instrument_put`). 본문 {label, account}.
    pub async fn ledger_instrument(&self, d: D) -> R {
        let w = self.keeper(&d)?;
        let mut p = d.clone();
        p.shift_remove("actor");
        self.sj(&format!("select ledger.instrument_put({w}, {})", jsonb(&Value::Dict(p)))).await
    }

    /// 옛 원장 이관(`engram-ledger-migrate` 가 만든 플랜). `apply` 가 거짓이면 미리 보기다.
    /// DB 가 넣은 뒤 장부에서 다시 세어 `expect` 와 다르면 모두 되돌리고 보고만 돌려준다(`ledger.migrate`).
    pub async fn ledger_migrate(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let mut plan = d.clone();
        plan.shift_remove("actor");
        self.sj(&format!("select ledger.migrate({w}, {})", jsonb(&Value::Dict(plan)))).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_spans() {
        assert_eq!(months_between("2026-01-01", "2026-12-01"), 12);
        assert_eq!(months_between("2026-11-01", "2027-02-01"), 4);
        assert_eq!(months_between("2026-03-01", "2026-02-01"), 0);
    }

    #[test]
    fn months() {
        assert_eq!(month("2026-11").as_deref(), Some("2026-11-01"));
        for bad in ["2026-13", "2026-1", "26-11", "2026-11-01", ""] {
            assert_eq!(month(bad), None, "{bad}");
        }
    }
}
