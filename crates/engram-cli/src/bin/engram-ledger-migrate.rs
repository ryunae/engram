//! engram-ledger-migrate. 옛 원장(구글시트 「원장」·「계좌」 탭 CSV)을 장부(모듈 ledger)로 한 번 옮긴다.
//!
//! ```text
//! engram-ledger-migrate --ledger 원장.csv --accounts 계좌.csv \
//!   --expect rows=…,sum=…,income=…,expense=…,offset=…,debt=… \
//!   [--same 체크카드=통장]… [--apply] [--plan-out plan.json] [--actor 소유자] [--config engram.toml]
//! ```
//!
//! 대사는 세 번 한다. ① `--expect`(시트 월별요약 탭의 숫자)를 CSV 에서 다시 센 값과 맞춘다. ② API(`POST /ledger/migrate`,
//! owner)가 DB 에 넣고 확정한 뒤 장부 줄에서 다시 센다(`ledger.migrate_report`). ③ 하나라도 다르면 DB 가 모두 되돌린다.
//! `--apply` 가 없으면 미리 보기다(DB 에 넣어 보고 세고 되돌린다). 종료: 0 대사 맞음, 1 다름·거절, 2 입력 오류.

use std::collections::BTreeMap;
use std::time::Duration;

use engram_cli::ledger_migrate::{TOTAL_KEYS, Totals, build, read_accounts, read_ledger, sheet_totals};
use engram_cli::{Stop, http};
use engram_core::config::load_config;
use engram_core::json::{Value, dumps, dumps_indent};
use indexmap::IndexMap;
use sha2::{Digest, Sha256};

const USAGE: &str = "쓰는 법: engram-ledger-migrate --ledger 원장.csv --accounts 계좌.csv \
--expect rows=N,sum=N,income=N,expense=N,offset=N,debt=N [--same 계좌=계좌]... [--apply] [--plan-out 파일] [--actor 이름] [--config 파일]";
/// DB 문 시간 한도(110초)보다 조금 짧게.
const WAIT: Duration = Duration::from_secs(105);

struct Args {
    ledger: String,
    accounts: String,
    expect: Totals,
    same: BTreeMap<String, String>,
    apply: bool,
    plan_out: Option<String>,
    actor: Option<String>,
    config: String,
}

fn args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let (mut ledger, mut accounts, mut expect, mut plan_out, mut actor) = (None, None, None, None, None);
    let mut same = BTreeMap::new();
    let mut apply = false;
    let mut config =
        std::env::var("ENGRAM_CONFIG").ok().filter(|c| !c.is_empty()).unwrap_or(engram_cli::commands::DEFAULT_CONFIG.to_owned());
    while let Some(a) = it.next() {
        let mut val = || it.next().ok_or_else(|| format!("{a} 뒤에 값이 없음"));
        match a.as_str() {
            "--ledger" => ledger = Some(val()?),
            "--accounts" => accounts = Some(val()?),
            "--expect" => expect = Some(Totals::parse(&val()?)?),
            "--same" => {
                let v = val()?;
                let (from, to) = v.split_once('=').ok_or("--same 은 계좌=계좌")?;
                same.insert(from.trim().to_owned(), to.trim().to_owned());
            }
            "--apply" => apply = true,
            "--plan-out" => plan_out = Some(val()?),
            "--actor" => actor = Some(val()?),
            "--config" => config = val()?,
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("모르는 인자: {other}")),
        }
    }
    Ok(Args {
        ledger: ledger.ok_or("--ledger 가 없음")?,
        accounts: accounts.ok_or("--accounts 가 없음")?,
        expect: expect.ok_or("--expect 가 없음(시트 월별요약 탭의 숫자)")?,
        same,
        apply,
        plan_out,
        actor,
        config,
    })
}

fn num(v: Option<&Value>) -> String {
    match v {
        Some(Value::Int(n)) => n.clone(),
        Some(Value::Float(f)) => f.to_string(),
        Some(other) => dumps(other, false, false),
        None => "-".to_owned(),
    }
}

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    let Value::Dict(m) = v else { return None };
    m.get(k)
}

fn run() -> Result<i32, String> {
    let a = match args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("engram-ledger-migrate: {e}");
            }
            eprintln!("{USAGE}");
            return Ok(2);
        }
    };
    let read = |p: &str| std::fs::read(p).map_err(|e| format!("{p}: {e}"));
    let bytes = read(&a.ledger)?;
    let text = String::from_utf8(bytes.clone()).map_err(|_| format!("{}: UTF-8 이 아님(시트에서 CSV 로 받은 파일을 쓴다)", a.ledger))?;
    let rows = read_ledger(&text)?;
    let acc_text = String::from_utf8(read(&a.accounts)?).map_err(|_| format!("{}: UTF-8 이 아님", a.accounts))?;
    let sheet = read_accounts(&acc_text)?;

    // ① 시트 숫자와 CSV 를 맞춘다
    let local = sheet_totals(&rows);
    println!("① 시트 숫자(--expect) ↔ CSV 다시 센 값");
    let mut off = false;
    for k in TOTAL_KEYS {
        let same = a.expect.get(k) == local.get(k);
        off |= !same;
        println!("  {k:<8} {:>14} {:>14}  {}", a.expect.get(k), local.get(k), if same { "같음" } else { "다름" });
    }
    if off {
        println!("CSV 가 시트 숫자와 다르다. 회계에 보내지 않았다");
        return Ok(1);
    }

    let fingerprint: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    let plan = build(&rows, &sheet, &a.same, a.expect, &fingerprint)?;
    println!(
        "플랜: 거래 {}건(본인 이체 짝 {}쌍을 하나로), 중복 줄 {}건은 거래 없이 기록만, 이관 보류 {}건 {:?}, 귀속월≠거래월 {}줄",
        plan.txns,
        plan.pairs,
        plan.duplicates,
        plan.held.len(),
        plan.held,
        plan.shifted
    );
    if let Some(p) = &a.plan_out {
        std::fs::write(p, dumps_indent(&Value::Dict(plan.body.clone()))).map_err(|e| format!("{p}: {e}"))?;
        println!("플랜을 {p} 에 썼다");
    }

    // ② 장부에 보낸다(미리 보기면 DB 가 넣어 보고 되돌린다)
    let conf = load_config(&a.config).map_err(|e| format!("{}: {e}", a.config))?;
    if let Some(dir) = conf.get("token_dir").and_then(|v| v.as_str()).filter(|d| !d.is_empty()) {
        let _ = http::TOKEN_DIR.set(engram_core::expand(dir));
    }
    let url = conf.get("engram_url").and_then(|v| v.as_str()).ok_or("설정에 engram_url 이 없음")?;
    let actor = a
        .actor
        .clone()
        .or_else(|| conf.get("owner_actor").and_then(|v| v.as_str()).map(str::to_owned))
        .ok_or("--actor 도 owner_actor 도 없음")?;
    let mut body = IndexMap::new();
    body.insert("actor".to_owned(), Value::str(actor));
    body.insert("apply".to_owned(), Value::Bool(a.apply));
    body.extend(plan.body);
    let raw = dumps(&Value::Dict(body), false, false).into_bytes();
    let rep = match http::call(url, "POST", "/ledger/migrate", Some(&raw), WAIT) {
        Ok(v) => v,
        Err(Stop::Api(st, _)) if st.unanswered() => return Err(format!("API 에 닿지 않음({url}, {})", st.text())),
        Err(Stop::Api(st, b)) => {
            println!("회계가 거절했다({}): {}", st.text(), dumps(&b, false, false));
            return Ok(1);
        }
        Err(e) => return Err(format!("{e:?}")),
    };

    println!("② 시트 숫자 ↔ 회계에서 다시 센 값");
    let (exp, got) = (get(&rep, "expect"), get(&rep, "got"));
    for k in TOTAL_KEYS {
        let (e, g) = (num(exp.and_then(|v| get(v, k))), num(got.and_then(|v| get(v, k))));
        println!("  {k:<8} {e:>14} {g:>14}  {}", if e == g { "같음" } else { "다름" });
    }
    for k in ["unbalanced", "unlinked", "txns", "needs_review"] {
        println!("  {k:<12} {}", num(get(&rep, k)));
    }
    if let Some(m) = get(&rep, "months") {
        println!("  달별 거래 {}", dumps(m, false, false));
    }
    let ok = get(&rep, "ok") == Some(&Value::Bool(true));
    let applied = get(&rep, "applied") == Some(&Value::Bool(true));
    println!(
        "{}",
        match (ok, applied) {
            (true, true) => "③ 대사 맞음. 회계에 넣고 확정했다(source migrate)",
            (true, false) => "③ 대사 맞음. 미리 보기라 넣은 것을 되돌렸다. 넣으려면 같은 명령에 --apply",
            (false, _) => "③ 대사가 다르다. 넣은 것을 모두 되돌렸다",
        }
    );
    Ok(if ok { 0 } else { 1 })
}

fn main() {
    let code = run().unwrap_or_else(|e| {
        eprintln!("engram-ledger-migrate: {e}");
        2
    });
    std::process::exit(code);
}
