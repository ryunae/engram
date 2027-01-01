//! 회계 화면(/ledger, 모듈 ledger)도 다른 화면과 같은 칸·단추를 쓴다(2026-12-01).
//! 회계 화면이 칸·단추를 따로 그려, 드롭다운에 브라우저 기본 화살표가 나오고(공용 화살표 규칙이 `form` 안에만 걸렸다),
//! PC 에서도 칸·단추가 44px 이었고, 보조 단추에 안내 글 class(`.sub`)가 붙어 글자가 12px 로 작았다.
//! 이 시험은 PC·아이패드·폰 폭에서 본다: 드롭다운은 기본 모양을 끄고 공용 화살표를 그리며, 입력 칸·드롭다운 높이는 `--ctl-l`, 단추는 `--ctl` 이상,
//! 단추 글자는 공용 단추와 같은 크기, 주 단추는 화면 칸마다 많아야 하나.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `LEDGER_LOOK_SHOTS=<폴더>` 면 화면을 png 로 남긴다(PR 에 붙이는 전후 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("LEDGER_LOOK_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": true}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

fn accounts() -> Value {
    json!([
        {"code": "A.BANK", "name": "생활 통장", "type": "asset"},
        {"code": "L.CARD", "name": "신용카드", "type": "liability"},
        {"code": "E.FOOD", "name": "식비", "type": "expense"},
        {"code": "E.SUB", "name": "구독", "type": "expense"},
        {"code": "I.SALES", "name": "매출", "type": "income"}
    ])
}

fn entities() -> Value {
    json!([{"code": "me", "name": "개인"}, {"code": "biz", "name": "사업"}])
}

fn txn(id: i64, state: &str, cp: &str, cat: &str, amount: i64) -> Value {
    json!({
        "id": id, "version": 1, "state": state, "review": "needs_review", "date": "2026-11-28", "counterparty": cp, "memo": "", "source": "migrate",
        "receipts": [],
        "lines": [
            {"account": "A.BANK", "account_name": "생활 통장", "type": "asset", "amount": -amount, "entity": "me"},
            {"account": cat, "account_name": "식비", "type": "expense", "amount": amount, "entity": "me"}
        ]
    })
}

/// 받은 내역: 처음 보는 카드 하나, 규칙으로 자동 분류된 커피 둘, 장부에 같은 금액이 있는 줄 하나,
/// 분류 못 정한 같은 거래처 둘(명세서 분류 「구독료」), 자동 확정 상한을 넘는 줄 하나, 에이전트 앱(pickle)이 넣은 줄 하나.
/// 최근 확정 묶음 둘(하나는 마감한 달).
fn inbox() -> Value {
    let row = |n: i64, day: &str, cp: &str, amount: i64, same: Value, plan: Value| {
        json!({"import_id": 7, "row_no": n, "date": day, "time": "08:30:00", "amount": amount, "counterparty": cp, "category_hint": if cp == "넷플" { "구독료" } else { "" },
               "instrument": "신용카드(0000)", "side": "out", "account": "L.CARD", "gateway": false, "same": same, "plan": plan})
    };
    let food = json!({"account": "E.FOOD", "entity": "me", "by": "rule"});
    let mut app =
        row(7, "2026-11-08", "분식집", -8000, Value::Null, json!({"account": "E.FOOD", "entity": "me", "by": "rule", "wait": "door"}));
    app["by"] = json!("pickle");
    json!({
        "rows": [
            row(1, "2026-11-03", "커피집", -4500, Value::Null, food.clone()),
            row(2, "2026-11-04", "커피집", -4500, Value::Null, food),
            row(3, "2026-11-03", "동네 마트", -12000, json!([1]), json!({"wait": "same"})),
            row(4, "2026-11-05", "넷플", -17000, Value::Null, json!({"wait": "category"})),
            row(5, "2026-11-06", "넷플", -17000, Value::Null, json!({"wait": "category"})),
            row(6, "2026-11-07", "가구점", -450000, Value::Null, json!({"account": "E.FOOD", "by": "map", "wait": "large"})),
            app
        ],
        "unknown": [{"label": "새카드(1111)", "count": 2}],
        "instruments": [{"label": "신용카드(0000)", "account": "L.CARD"}],
        "auto": 2,
        "auto_max": 300000,
        "labels": [{"label": "구독료", "side": "out", "count": 2}],
        "maps": [],
        "runs": [
            {"run": 3, "n": 12, "total": -80000, "actor": "owner", "at": "2026-12-07T06:00:00Z", "locked": false},
            {"run": 2, "n": 4, "total": -9000, "actor": "owner", "at": "2026-11-30T06:00:00Z", "locked": true}
        ],
        "waiting": 8
    })
}

fn routes() -> Routes {
    let waiting = json!([
        txn(1, "posted", "동네 마트", "E.FOOD", 12000),
        txn(2, "posted", "동네 마트", "E.FOOD", 8000),
        txn(3, "draft", "편의점", "E.FOOD", 3500),
        txn(4, "posted", "ATM", "E.FOOD", 50000)
    ]);
    let groups = json!([
        {"counterparty": "동네 마트", "n": 2, "total": -20000, "account": "E.FOOD", "account_name": "식비", "entity_name": "개인", "side": "out",
         "items": [{"id": 1, "version": 1}, {"id": 2, "version": 1}], "rule": null}
    ]);
    let rules = json!([{"pattern": "넷플", "side": "out", "account_name": "구독", "entity_name": "개인"}]);
    let month = &now_day()[..7];
    let year = &now_day()[..4];
    board()
        .set(
            format!("/ledger/pnl?from={year}-01&to={year}-12"),
            json!({"months": [{"month": format!("{year}-10"), "income": 3000000, "expense": 1800000}, {"month": format!("{year}-11"), "income": 2500000, "expense": 2100000}],
                   "total": {"income": 5500000, "expense": 3900000, "net": 1600000},
                   "accounts": [{"type": "expense", "name": "식비", "total": 900000}, {"type": "expense", "name": "구독", "total": 120000}, {"type": "income", "name": "매출", "total": 5500000}],
                   "drafts": 1}),
        )
        .set(
            format!("/ledger/pnl/by?by=project&from={year}-01-01&to={year}-12-31"),
            json!({"rows": [{"key": 1, "name": "가게", "income": 5500000, "expense": 2000000, "net": 3500000}, {"key": null, "name": null, "income": 0, "expense": 1900000, "net": -1900000}]}),
        )
        .set(
            format!("/ledger/vat?year={year}"),
            json!({"periods": [{"period": "Q4", "sales_supply": 5000000, "output_tax": 500000, "input_tax": 120000, "net": 380000}], "vat_accounts": {"input": "VAT.IN"}}),
        )
        .set("/ledger/periods", json!([{"month": "2026-11", "status": "open", "intact": null}, {"month": "2026-10", "status": "locked", "intact": true}]))
        .set("/ledger/integrity", json!({"ok": true}))
        .set(
            "/ledger/lock-check?month=2026-11",
            json!({"month": "2026-11", "locked": false, "drafts": 1, "needs_review": 3, "missing_receipts": 0,
                   "balance_mismatch": [{"account": "A.BANK", "name": "생활 통장", "as_of": "2026-11-30", "balance": 500000, "ledger": 480000}],
                   "auto": 70, "inbox_new": 2, "ok": false}),
        )
        .set("/ledger/txns?month=2026-11&state=posted&limit=1", json!([txn(1, "posted", "동네 마트", "E.FOOD", 12000)]))
        .set(
            "/ledger/balances",
            json!([{"code": "A.BANK", "name": "생활 통장", "type": "asset", "now": 480000, "checked": {"as_of": "2026-11-30", "balance": 500000, "ledger": 480000}},
                   {"code": "L.CARD", "name": "신용카드", "type": "liability", "now": -320000, "checked": null}]),
        )
        .set("/ledger/txns?waiting=1&limit=1000", waiting.clone())
        .set("/ledger/review-groups", groups)
        .set("/ledger/rules", rules)
        .set("/ledger/inbox", inbox())
        .set("/ledger/accounts", accounts())
        .set("/ledger/entities", entities())
        .set(format!("/ledger/txns?month={month}&limit=1000"), waiting)
        .set(format!("/ledger/pnl?from={month}&to={month}"), json!({"total": {"income": 0, "expense": 73500, "net": -73500}}))
        .set(prev_api(), json!({"total": {"income": 0, "expense": 60000, "net": -60000}}))
        .set("/ledger/txn?id=1", txn(1, "posted", "동네 마트", "E.FOOD", 12000))
        .set(
            "/ledger/find?limit=200&min=10000",
            json!({"rows": [txn(4, "posted", "ATM", "E.FOOD", 50000), txn(1, "posted", "동네 마트", "E.FOOD", 12000)], "more": true}),
        )
        .set(
            "/ledger/accounts?archived=1",
            json!([
                {"code": "A.BANK", "name": "생활 통장", "type": "asset", "institution": "은행", "lines": 40, "archived": false},
                {"code": "E.FOOD", "name": "식비", "type": "expense", "lines": 12, "archived": false},
                {"code": "E.NEW", "name": "새 분류", "type": "expense", "lines": 0, "archived": false},
                {"code": "E.OLD", "name": "옛 분류", "type": "expense", "lines": 3, "archived": true}
            ]),
        )
}

/// 입력 화면이 지난달 비교로 읽는 길: 지난달 1일부터 오늘과 같은 날(그 날이 없으면 그 달 끝)까지.
fn prev_api() -> String {
    let day = now_day();
    let (y, m, d): (i32, u32, u32) = (day[..4].parse().unwrap(), day[5..7].parse().unwrap(), day[8..].parse().unwrap());
    let (y, m) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
    let last = match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    format!("/ledger/pnl/by?by=project&from={y:04}-{m:02}-01&to={y:04}-{m:02}-{:02}", d.min(last))
}

/// 고르기 칸에서 「새 계정 추가」를 고른다(브라우저 고르기 창 없이).
const PICK_NEW: &str = r#"(() => { const s = document.querySelector('.lgrp select[name=account]'); s.focus(); s.value = '__new'; s.dispatchEvent(new Event('change', {bubbles: true})); return true })()"#;

/// 화면 칸마다: 드롭다운 기본 모양, 입력 높이, 단추 높이·글자 크기, 주 단추 수.
const LOOK: &str = r#"(() => {
  const css = getComputedStyle(document.documentElement);
  const px = k => parseFloat(css.getPropertyValue(k));
  const name = el => el.tagName.toLowerCase() + (el.name ? `[${el.name}]` : '') + (el.textContent.trim() ? ` '${el.textContent.trim().slice(0, 12)}'` : '');
  const shown = el => el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden';
  const bad = [];
  const main = document.querySelector('main');
  for (const s of main.querySelectorAll('select')) {
    if (!shown(s)) continue;
    if (getComputedStyle(s).appearance !== 'none') bad.push(`${name(s)}: 기본 화살표`);
    if (getComputedStyle(s).backgroundImage === 'none') bad.push(`${name(s)}: 공용 화살표가 없다`);
  }
  for (const el of main.querySelectorAll('input:not([type=checkbox],[type=radio],[type=file],[type=hidden]),select')) {
    if (!shown(el)) continue;
    const h = el.getBoundingClientRect().height;
    if (Math.abs(h - px('--ctl-l')) > .5) bad.push(`${name(el)}: 높이 ${h}`);
  }
  const ref = document.createElement('button');
  document.body.append(ref);
  const bfs = parseFloat(getComputedStyle(ref).fontSize);
  ref.remove();
  for (const b of main.querySelectorAll('button')) {
    if (!shown(b)) continue;
    const r = b.getBoundingClientRect();
    if (r.height < px('--ctl') - .5) bad.push(`${name(b)}: 높이 ${r.height}`);
    if (r.height > px('--ctl') + .5 && !b.closest('.ldir')) bad.push(`${name(b)}: 높이 ${r.height} > --ctl`);
    if (parseFloat(getComputedStyle(b).fontSize) !== bfs) bad.push(`${name(b)}: 글자 ${getComputedStyle(b).fontSize}`);
  }
  for (const box of main.querySelectorAll('.acts,.lacts')) {
    const n = box.querySelectorAll(':scope>button.pri').length;
    if (n > 1) bad.push(`주 단추 ${n}개`);
  }
  return {bad};
})()"#;

#[test]
fn ledger_controls_follow_the_shared_look() {
    let w = Web::start(routes());
    let pages: Vec<(&str, &str, String)> = [
        ("review", "/ledger/review"),
        ("inbox", "/ledger/inbox"),
        ("home", "/ledger"),
        ("txn", "/ledger/txn/1"),
        ("accounts", "/ledger/accounts"),
        ("find", "/ledger/find?min=10000"),
        ("report", "/ledger/report"),
        ("close", "/ledger/close?month=2026-11"),
        ("balances", "/ledger/balances"),
    ]
    .into_iter()
    .map(|(k, path)| (k, path, w.body(path)))
    .collect();
    for (k, _, body) in &pages {
        assert!(body.contains(r#"class="lsheet fields "#), "{k}: 회계 화면 틀이 없다");
    }
    let mut c = Checks::new("browser_ledger_look.rs");
    let mut b = common::browser();
    for (view, at) in [(View::new(1280, 900), "pc"), (View::new(1024, 1366).phone(), "ipad"), (View::new(390, 844).phone(), "phone")] {
        for (k, path, body) in &pages {
            let body = body.clone();
            let mut p = b.page(view.clone(), move |r: &Req| match r.navigation {
                true => Answer::html(&body, ""),
                false => Answer::Abort,
            });
            p.goto(&format!("http://engram.test{path}"));
            p.wait_shown("main .lsheet");
            if *k == "txn" {
                p.click(r#"button[data-act="fix"]"#);
                p.wait_shown(".lfix");
            }
            if *k == "accounts" {
                p.click(r#"button[data-act="acc-edit"]"#);
                p.wait_shown("form.laccf");
            }
            if *k == "review" {
                p.eval(PICK_NEW);
                p.wait_shown(".lnewacc");
            }
            shot(&mut p, &format!("{at}-{k}"));
            let got = p.eval(LOOK);
            let mut a = Asserts::default();
            a.eq(got["bad"].clone(), json!([]), format!("{at} {path}: 공용 칸, 단추 모양과 다르다"));
            a.check(&mut c, format!("{at} {path}: 회계 칸, 단추가 공용 모양"));
        }
    }
}

/// 검토 묶음의 분류 칸에서 새 계정을 만들면, 새로 고치지 않고 그 칸에 바로 골라진다.
/// 거래가 있는 계정은 고치기 칸에서 종류를 못 바꾼다.
#[test]
fn ledger_new_account_from_the_review_dropdown() {
    let w = Web::start(routes());
    let review = w.body("/ledger/review");
    let accounts = w.body("/ledger/accounts");
    let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut c = Checks::new("browser_ledger_look.rs");
    let mut b = common::browser();
    let got = sent.clone();
    let mut p = b.page(View::new(390, 844).phone(), move |r: &Req| match (r.navigation, r.url.ends_with("/ledger/act")) {
        (true, _) => Answer::html(&review, ""),
        (false, true) => {
            got.lock().unwrap().push(r.json());
            Answer::json(200, &json!({"ok": true, "op": "account", "out": {"code": "E.U1", "name": "반려견", "type": "expense"}}))
        }
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/ledger/review");
    p.wait_shown("main .lsheet");
    p.eval(PICK_NEW);
    p.wait_shown(".lnewacc");
    p.fill(".lnewacc input[name=acc_name]", "반려견");
    p.eval("document.querySelector('.lnewacc button.pri').scrollIntoView({block: 'center'}); true");
    p.click(".lnewacc button.pri");
    p.wait_for("document.querySelector('.lgrp select[name=account]').value === 'E.U1'");
    let mut a = Asserts::default();
    a.eq(sent.lock().unwrap().clone(), vec![json!({"op": "account", "new": true, "name": "반려견", "type": "expense"})], "새 계정 요청");
    let after = p.eval(
        r#"({box: !!document.querySelector('.lnewacc'), picks: JSON.parse(document.querySelector('[data-picks]').dataset.picks).accounts.some(x => x[0] === 'E.U1'), group: document.querySelector('.lgrp select[name=account] option[value="E.U1"]').parentElement.label})"#,
    );
    a.eq(after, json!({"box": false, "picks": true, "group": "지출"}), "새 계정이 지출 묶음에 들어가고 칸이 닫힌다");
    a.check(&mut c, "검토 드롭다운에서 새 계정 추가");
    drop(p);

    let mut p = b.page(View::new(1280, 900), move |r: &Req| match r.navigation {
        true => Answer::html(&accounts, ""),
        false => Answer::Abort,
    });
    p.goto("http://engram.test/ledger/accounts");
    p.wait_shown("main .lsheet");
    let mut a = Asserts::default();
    let shown = p.eval(
        r#"[...document.querySelectorAll('.lacc')].map(li => { li.querySelector('button[data-act="acc-edit"]').click(); const f = li.querySelector('form.laccf'); return [JSON.parse(li.dataset.acc).code, f.elements.type.disabled, f.querySelector('.acts button:nth-child(2)').textContent] })"#,
    );
    a.eq(
        shown,
        json!([["E.FOOD", true, "보관"], ["E.NEW", false, "보관"], ["A.BANK", true, "보관"], ["E.OLD", true, "보관 해제"]]),
        "거래가 있으면 종류를 못 바꾸고, 보관한 계정은 보관 해제",
    );
    a.check(&mut c, "계정 수정 칸");
}

/// 결제수단 연결 칸의 「새 계정 추가」: 종류는 통장·카드(카드 이름이면 부채 먼저)만 고를 수 있고,
/// 같은 이름이 이미 있다는 답이 오면 목록의 그 계정을 바로 고르거나(목록에 있을 때), 계정 화면으로 안내한다(없을 때).
#[test]
fn ledger_new_account_from_the_instrument_dropdown() {
    let w = Web::start(routes());
    let inbox = w.body("/ledger/inbox");
    let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut c = Checks::new("browser_ledger_look.rs");
    let mut b = common::browser();
    let got = sent.clone();
    let mut p = b.page(View::new(390, 844).phone(), move |r: &Req| match (r.navigation, r.url.ends_with("/ledger/act")) {
        (true, _) => Answer::html(&inbox, ""),
        (false, true) => {
            got.lock().unwrap().push(r.json());
            Answer::json(409, &json!({"error": "account_taken"}))
        }
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/ledger/inbox");
    p.wait_shown("main .lsheet");
    let pick = r#"(() => { const s = document.querySelector('.linst select'); s.focus(); s.value = '__new'; s.dispatchEvent(new Event('change', {bubbles: true})); return true })()"#;
    p.eval(pick);
    p.wait_shown(".linst .lnewacc");
    let mut a = Asserts::default();
    let kinds = p.eval(r#"[...document.querySelectorAll('.linst .lnewacc select[name=acc_type] option')].map(o => [o.value, o.selected])"#);
    a.eq(kinds, json!([["asset", false], ["liability", true]]), "카드 이름이면 부채가 먼저 골라지고 지출, 수입은 없다");
    // 목록에 없는 같은 이름(다른 화면에서 보관 안 한 같은 종류): 계정 화면으로 안내
    p.fill(".linst .lnewacc input[name=acc_name]", "새카드");
    p.click(".linst .lnewacc button.pri");
    p.wait_for("document.querySelector('.linst .lnewacc .msg').textContent.includes('계정 화면')");
    // 목록에 있는 같은 이름: 그 계정을 고르고 칸을 닫는다
    p.fill(".linst .lnewacc input[name=acc_name]", "생활 통장");
    p.eval("document.querySelector('.linst .lnewacc select[name=acc_type]').value = 'asset'; true");
    p.click(".linst .lnewacc button.pri");
    p.wait_for("!document.querySelector('.linst .lnewacc')");
    a.eq(p.eval("document.querySelector('.linst select').value"), json!("A.BANK"), "같은 이름 계정이 골라진다");
    a.eq(
        sent.lock().unwrap().clone(),
        vec![
            json!({"op": "account", "new": true, "name": "새카드", "type": "liability"}),
            json!({"op": "account", "new": true, "name": "생활 통장", "type": "asset"}),
        ],
        "새 계정 요청",
    );
    a.check(&mut c, "결제수단 연결에서 새 계정 추가");
}

/// 받은 내역 화면(2026-12-07): 위에서 아래로 요약 한 줄과 「N건 확정」, 결제수단 연결, 분류 짝짓기, 확인 필요(까닭별 묶음), 자동 분류(분류별, 접힘), 최근 확정.
/// 줄을 누르면 그 아래에서 분류를 고쳐 확정한다. 같은 거래처가 여럿이면 「다음에도 같은 분류」가 켜져 있다.
/// 검토 화면: 옛 시트에서 가져온 묶음은 「확인 못 함」으로 끝낸다.
#[test]
fn ledger_inbox_and_unverified_buttons() {
    let w = Web::start(routes());
    let inbox_html = w.body("/ledger/inbox");
    let review = w.body("/ledger/review");
    let main = w.main("/ledger/inbox");
    assert!(main.contains("받은 내역") && !main.contains('\u{b7}'), "가운뎃점 없이: {main}");
    assert!(main.contains("신용카드(0000) | 08:30 | 구독료<") && !main.contains("08:30:00"), "시각은 시:분까지만: {main}");
    assert!(main.contains("300,000원보다 큰 금액"), "큰 금액 안내에 상한: {main}");
    assert!(main.contains("신용카드(0000) | 08:30 | 앱\u{a0}pickle<"), "앱이 넣은 줄은 그 앱 이름표: {main}");
    let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut c = Checks::new("browser_ledger_look.rs");
    let mut b = common::browser();
    let got = sent.clone();
    let mut p = b.page(View::new(390, 844).phone(), move |r: &Req| match (r.navigation, r.url.ends_with("/ledger/act")) {
        (true, _) => Answer::html(if r.url.ends_with("/ledger/review") { &review } else { &inbox_html }, ""),
        (false, true) => {
            got.lock().unwrap().push(r.json());
            Answer::json(409, &json!({"error": "no_category"}))
        }
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/ledger/inbox");
    p.wait_shown("main .lsheet");
    let mut a = Asserts::default();
    let state = p.eval(
        r#"(() => { const rows = [...document.querySelectorAll('details.rowfix')]; return {
            sections: [...document.querySelectorAll('.linbox>section>h2')].map(h => h.firstChild.textContent.trim()),
            auto: document.querySelector('button[data-act=inb-auto]').dataset.expect,
            groups: [...document.querySelectorAll('details.grp')].map(g => [g.querySelector('summary b').textContent, g.open]),
            picked: rows.map(r => [r.querySelector('summary b').textContent, r.querySelector('select[name=account]')?.value ?? null, r.querySelector('input[name=save]')?.checked ?? null]),
            pri: rows.map(r => r.querySelector('.rb button.pri')?.dataset.act ?? null),
            undo: [...document.querySelectorAll('.lruns li')].map(li => !!li.querySelector('button[data-act=inb-undo]')) } })()"#,
    );
    a.eq(
        state,
        json!({
            "sections": ["받은 내역", "결제수단 연결", "분류 짝짓기", "확인 필요", "자동 분류", "최근 확정"],
            "auto": "2",
            "groups": [["장부에 같은 금액", true], ["분류 필요", true], ["큰 금액", true], ["앱이 넣은 내역", true], ["식비", false]],
            "picked": [["동네 마트", "", false], ["넷플", "", true], ["넷플", "", true], ["가구점", "E.FOOD", false], ["분식집", "E.FOOD", false],
                       ["커피집", "E.FOOD", false], ["커피집", "E.FOOD", false]],
            "pri": ["inb-same", "inb-one", "inb-one", "inb-one", "inb-one", "inb-one", "inb-one"],
            "undo": [true, false]
        }),
        "읽는 순서, 미리 고른 분류, 같은 거래처면 규칙 켜 둠, 마감한 묶음은 취소 없음",
    );
    // 폰 폭: 탭이 한 줄에 다 보이고, 줄을 열면 분류와 개인/사업이 나란하고, 거래처 키워드 칸은 규칙을 켤 때만 나온다
    let phone = p.eval(
        r#"(() => { const r = document.querySelectorAll('details.rowfix')[1]; r.open = true;
            const top = n => r.querySelector(`select[name=${n}]`).getBoundingClientRect().top,
            t = document.querySelector('.ltabs'), pat = r.querySelector('.lpat'), save = r.querySelector('input[name=save]'), shown = pat.getClientRects().length > 0;
            save.click(); const hidden = pat.getClientRects().length === 0; save.click();
            return {row: Math.abs(top('account') - top('entity')) < 1, tabs: t.scrollWidth <= t.clientWidth, hidden, shown, label: pat.firstChild.textContent,
                    wide: document.documentElement.scrollWidth <= document.documentElement.clientWidth} })()"#,
    );
    a.eq(
        phone,
        json!({"row": true, "tabs": true, "hidden": true, "shown": true, "label": "거래처 키워드", "wide": true}),
        "폰 폭 받은 내역 줄",
    );
    // 결제수단 연결, 한 번에 확정, 분류 짝짓기
    p.eval("document.querySelector('.linst select').value = 'A.BANK'; document.querySelector('.linst button').click(); true");
    p.wait_for("document.querySelector('.linst .msg').textContent !== '' && !document.querySelector('.linst button').disabled");
    p.eval("document.querySelector('button[data-act=inb-auto]').click(); true");
    p.wait_for("!document.querySelector('button[data-act=inb-auto]').disabled");
    p.eval("document.querySelector('.lmaps select').value = 'E.SUB'; document.querySelector('.lmaps button').click(); true");
    p.wait_for("!document.querySelector('.lmaps button').disabled");
    // 줄 하나: 분류를 안 고르면 보내지 않고, 고르면 규칙과 함께 확정. 같은 거래로 잇기, 묶음 취소
    let r1 = "document.querySelectorAll('details.rowfix')[1]";
    p.eval(&format!("{r1}.open = true; {r1}.querySelector('button[data-act=inb-one]').click(); true"));
    p.wait_for(&format!("{r1}.querySelector('.msg').textContent.includes('분류')"));
    p.eval(&format!(
        "{r1}.querySelector('select[name=account]').value = 'E.SUB'; {r1}.querySelector('button[data-act=inb-one]').click(); true"
    ));
    p.wait_for(&format!("!{r1}.querySelector('button[data-act=inb-one]').disabled"));
    p.eval("const r = document.querySelector('details.rowfix'); r.open = true; r.querySelector('button[data-act=inb-same]').click(); true");
    p.wait_for("!document.querySelector('details.rowfix button[data-act=inb-same]').disabled");
    p.eval("document.querySelector('button[data-act=inb-undo]').click(); true");
    p.wait_for("[...document.querySelectorAll('.lruns .msg')].some(m => m.textContent.includes('분류'))");
    a.eq(
        sent.lock().unwrap().clone(),
        vec![
            json!({"op": "instrument", "label": "새카드(1111)", "account": "A.BANK"}),
            json!({"op": "inbox-auto", "expect": 2}),
            json!({"op": "category-map", "label": "구독료", "side": "out", "account": "E.SUB"}),
            json!({"op": "inbox-accept", "rows": [{"import_id": 7, "row_no": 4}], "category": "E.SUB", "entity": "", "pattern": "넷플"}),
            json!({"op": "inbox-skip", "rows": [{"import_id": 7, "row_no": 3}], "as": "matched", "txn": 1}),
            json!({"op": "inbox-undo", "run": 3}),
        ],
        "받은 내역 요청",
    );
    a.check(&mut c, "받은 내역 연결, 한 번에 확정, 짝짓기, 줄 하나 확정, 같은 거래, 묶음 취소");
    sent.lock().unwrap().clear();
    p.goto("http://engram.test/ledger/review");
    p.wait_shown("main .lsheet");
    p.eval("document.querySelector('.lgrp button[data-act=grp-unv]').click(); true");
    p.wait_for("!document.querySelector('.lgrp button[data-act=grp-unv]').disabled");
    let mut a = Asserts::default();
    a.eq(
        sent.lock().unwrap().clone(),
        vec![json!({"op": "reclass", "items": [{"id": 1, "version": 1}, {"id": 2, "version": 1}], "unverified": true})],
        "확인 못 함 요청",
    );
    a.check(&mut c, "검토 묶음 확인 못 함");
}

/// 돈을 쓰는 흐름 셋: 검토에서 한 건 확인, 묶음 일괄 수정과 규칙 저장, 내역 추가.
/// 보낸 요청의 모양과, 빠진 값이 있으면 보내지 않고 알려 주는 것, 서버가 거절하면 쉬운 말로 알려 주는 것을 본다.
#[test]
fn ledger_review_rule_and_add_requests() {
    let w = Web::start(routes());
    let review = w.body("/ledger/review");
    let home = w.body("/ledger");
    let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut c = Checks::new("browser_ledger_look.rs");
    let mut b = common::browser();
    let got = sent.clone();
    let mut p = b.page(View::new(390, 844).phone(), move |r: &Req| match (r.navigation, r.url.ends_with("/ledger/act")) {
        (true, _) => Answer::html(if r.url.ends_with("/ledger/review") { &review } else { &home }, ""),
        (false, true) => {
            got.lock().unwrap().push(r.json());
            Answer::json(409, &json!({"error": "period_locked"}))
        }
        _ => Answer::Abort,
    });
    let said = |sel: &str| format!("document.querySelector('{sel}').textContent");
    let locked = "마감한 달이에요. 마감을 취소하거나 열린 달에 넣어 주세요.";

    p.goto("http://engram.test/ledger/review");
    p.wait_shown("main .lsheet");
    // 한 건 확인
    p.eval("document.querySelector('.lgrp .ltx button[data-act=ok]').click(); true");
    p.wait_for("!document.querySelector('.lgrp .ltx button[data-act=ok]').disabled");
    // 묶음 일괄 수정: 분류를 고르지 않으면 보내지 않는다
    let grp = ".lgrp .lgform";
    p.eval("document.querySelector('.lgrp select[name=account]').value = ''; document.querySelector('.lgrp button[data-act=grp-fix]').click(); true");
    let mut a = Asserts::default();
    a.eq(p.eval(&said(&format!("{grp} .msg"))), json!("분류를 선택해 주세요."), "분류 없이 일괄 수정");
    // 규칙 저장을 켜면 거래처 키워드 칸이 거래처 이름으로 채워져 나오고, 비우면 보내지 않는다
    let pat = p.eval(
        r#"(() => { const f = document.querySelector('.lgrp .lgform'), pat = f.querySelector('input[name=pattern]');
            f.querySelector('select[name=account]').value = 'E.SUB'; f.querySelector('select[name=entity]').value = 'biz';
            f.querySelector('input[name=save]').click(); const shown = pat.getClientRects().length > 0, first = pat.value;
            pat.value = ' '; f.querySelector('button[data-act=grp-fix]').click();
            const msg = f.querySelector('.msg').textContent; pat.value = '마트'; f.querySelector('button[data-act=grp-fix]').click();
            return {shown, first, msg} })()"#,
    );
    a.eq(pat, json!({"shown": true, "first": "동네 마트", "msg": "거래처 키워드를 입력해 주세요."}), "규칙 저장 칸");
    p.wait_for("!document.querySelector('.lgrp button[data-act=grp-fix]').disabled");
    a.eq(p.eval(&said(&format!("{grp} .msg"))), json!(locked), "서버가 거절한 까닭");
    a.eq(
        sent.lock().unwrap().clone(),
        vec![
            json!({"op": "review", "id": 1, "expected_version": 1, "review": "confirmed"}),
            json!({"op": "reclass", "items": [{"id": 1, "version": 1}, {"id": 2, "version": 1}], "account": "E.SUB", "entity": "biz", "pattern": "마트"}),
        ],
        "검토 요청",
    );
    a.check(&mut c, "검토 확인, 일괄 수정, 규칙 저장");
    sent.lock().unwrap().clear();

    p.goto("http://engram.test/ledger");
    p.wait_shown("form.ladd");
    let mut a = Asserts::default();
    // 금액이 없으면 보내지 않는다
    p.eval("document.querySelector('form.ladd').dispatchEvent(new Event('submit', {cancelable: true, bubbles: true})); true");
    a.eq(p.eval(&said("form.ladd .msg")), json!("금액을 입력해 주세요."), "금액 없이 저장");
    p.eval(
        r#"(() => { const f = document.querySelector('form.ladd').elements; f.amount.value = '12,000'; f.date.value = '2026-11-30';
            f.account.value = 'A.BANK'; f.category.value = 'E.FOOD'; f.entity.value = 'biz'; f.counterparty.value = ' 동네 마트 ';
            document.querySelector('form.ladd').dispatchEvent(new Event('submit', {cancelable: true, bubbles: true})); return true })()"#,
    );
    p.wait_for("!document.querySelector('form.ladd').elements.amount.disabled && document.querySelector('form.ladd .msg').textContent !== '저장 중'");
    a.eq(p.eval(&said("form.ladd .msg")), json!(locked), "서버가 거절한 까닭");
    // 수입은 금액이 양수로, 같은 계정끼리는 보내지 않는다
    p.eval(
        r#"(() => { const form = document.querySelector('form.ladd'), f = form.elements; form.querySelector('input[name=dir][value=in]').click();
            f.category.value = 'I.SALES'; f.amount.value = '500000'; f.counterparty.value = ''; f.memo.value = '11월';
            form.dispatchEvent(new Event('submit', {cancelable: true, bubbles: true})); return true })()"#,
    );
    p.wait_for("!document.querySelector('form.ladd').elements.amount.disabled && document.querySelector('form.ladd .msg').textContent !== '저장 중'");
    // 거절된 뒤 칸을 그대로 두고 다시 누르면 같은 열쇠(같은 거래 하나), 칸을 고치면 새 열쇠
    p.eval("document.querySelector('form.ladd').dispatchEvent(new Event('submit', {cancelable: true, bubbles: true})); true");
    p.wait_for("!document.querySelector('form.ladd').elements.amount.disabled && document.querySelector('form.ladd .msg').textContent !== '저장 중'");
    let mut got = sent.lock().unwrap().clone();
    let keys: Vec<String> = got
        .iter_mut()
        .map(|v| v.as_object_mut().and_then(|o| o.remove("request_id")).and_then(|k| k.as_str().map(str::to_owned)).unwrap_or_default())
        .collect();
    let hex32 = |k: &String| k.len() == 32 && k.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    a.eq(
        json!([keys.iter().all(hex32), keys.len() == 3 && keys[0] != keys[1] && keys[1] == keys[2]]),
        json!([true, true]),
        format!("내역 추가 열쇠 {keys:?}"),
    );
    let income = json!({"op": "add", "date": "2026-11-30", "account": "A.BANK", "category": "I.SALES", "amount": 500000, "entity": "biz", "memo": "11월", "counterparty": null});
    a.eq(
        got,
        vec![
            json!({"op": "add", "date": "2026-11-30", "account": "A.BANK", "category": "E.FOOD", "amount": -12000, "entity": "biz", "memo": null, "counterparty": "동네 마트"}),
            income.clone(),
            income,
        ],
        "내역 추가 요청",
    );
    a.check(&mut c, "내역 추가");
}

/// 계정의 연필을 누르면 칸이 높이 0 에서 펴지고 닫으면 접힌 뒤 빠진다(아래 줄이 한 번에 밀리지 않는다). 임시 내역을 삭제하면
/// 이름에 줄이 그어진 채 잠깐 머물고 접힌 뒤 한 번만 새로 고친다(2027-01-02).
#[test]
fn ledger_rows_unfold_and_fold_away() {
    let w = Web::start(routes());
    let (accounts, review) = (w.body("/ledger/accounts"), w.body("/ledger/review"));
    let loads = std::sync::Arc::new(std::sync::Mutex::new(0));
    let mut c = Checks::new("browser_ledger_look.rs");
    let mut b = common::browser();
    let count = loads.clone();
    let mut p = b.page(View::new(390, 844).phone().motion(), move |r: &Req| match (r.navigation, r.pathname()) {
        (true, "/ledger/accounts") => Answer::html(&accounts, ""),
        (true, _) => {
            *count.lock().unwrap() += 1;
            Answer::html(&review, "")
        }
        (false, "/ledger/act") => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    // 펴지고 접히는 중을 읽으므로 그동안을 늘린다
    let slow = "document.documentElement.style.cssText = '--t-slow:1600ms;--t-normal:1600ms;--t-linger:800ms'; true";
    let tall = |sel: &str| format!("document.querySelector('{sel}').getBoundingClientRect().height");
    let end = "document.getAnimations().forEach(x => x.finish()); true";
    let mut a = Asserts::default();
    p.goto("http://engram.test/ledger/accounts");
    p.wait_shown(r#"button[data-act="acc-edit"]"#);
    p.eval(slow);
    p.eval(r#"document.querySelector('button[data-act="acc-edit"]').click(); true"#);
    let first = p.eval(&tall("form.laccf")).as_f64().unwrap();
    p.eval(end);
    let full = p.eval(&tall("form.laccf")).as_f64().unwrap();
    a.ok(full > 120.0 && first < full / 2.0, format!("칸은 낮은 데서 펴진다: {first} → {full}"));
    p.eval(r#"document.querySelector('button[data-act="acc-edit"]').click(); true"#);
    a.eq(p.eval("document.querySelector('form.laccf')?.inert"), json!(true), "접히는 동안은 남아 있고 눌리지 않는다");
    p.eval(end);
    p.wait_for("!document.querySelector('form.laccf')");

    p.goto("http://engram.test/ledger/review");
    p.wait_shown(r#"button[data-act="discard"]"#);
    p.eval(slow);
    p.eval("window.__same = true; window.confirm = () => true; document.querySelector('button[data-act=\"discard\"]').click(); true");
    p.wait_for("document.querySelector('main li[data-ended=drop] .hit')");
    let name = p.eval("getComputedStyle(document.querySelector('main li[data-ended=drop] .lw>b')).textDecorationLine");
    a.eq(name, json!("line-through"), "버리는 줄은 이름에 줄이 그어진다");
    a.eq(*loads.lock().unwrap(), 1, "머무는 동안은 새로 고치지 않는다");
    p.wait_for("document.querySelector('main li[data-ended=drop]')?.inert === true");
    p.eval(end);
    p.wait_for("!window.__same && document.querySelector('main .lsheet')");
    a.eq(*loads.lock().unwrap(), 2, "접힌 뒤 한 번 새로 고친다");
    a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "errors");
    a.check(&mut c, "회계 줄은 펴지고 접히며 빠진다");
}

/// 찾기 화면(/ledger/find): 거름이 없으면 결과 칸을 비우고, 찾으면 달마다 묶고 건수와 들어온 돈, 나간 돈을 보인다.
/// 잘렸으면 좁혀 달라고 하고, 칸 꼴이 틀리면(API 400) 그 사정과 넣은 값을 그대로 둔다. 내역 화면에 찾기 칸이 있다.
#[test]
fn ledger_find_page() {
    let w =
        Web::start(routes().set("/ledger/find?limit=200&q=%EB%A7%88%ED%8A%B8&from=2026-01-01", json!({"rows": [], "more": false})).fail(
            "/ledger/find?limit=200&min=abc",
            400,
            json!({"error": "bad_request", "detail": "min 는 0 이상 금액"}),
        ));
    let home = w.body("/ledger");
    assert!(home.contains(r#"<form class="lq" method="get" action="/ledger/find" role="search">"#), "내역 화면에 찾기 칸이 없다");

    let blank = w.body("/ledger/find");
    assert!(blank.contains(r#"<form class="lfind card" method="get" action="/ledger/find""#), "{blank}");
    assert!(blank.contains(r#"<section class="lmain"></section>"#), "거름이 없으면 결과 칸에 안내 없이 비운다: {blank}");
    assert!(blank.contains(r#"<details class="lmore">"#), "거름이 없으면 자세한 칸은 접힌다");
    assert!(blank.contains(r#"<a href="/ledger" class="on" aria-current="page">내역</a>"#), "찾기는 내역 탭 아래");
    assert!(blank.contains(r#"<option value="E.FOOD">식비</option>"#), "계정 고르기");

    let got = w.body("/ledger/find?min=10000");
    for want in [
        "<b>2건</b>",
        r#"나간 돈 <span class="amt out">-62,000</span>"#,
        r#"<details class="lmore" open>"#,
        "앞의 2건만 보여요",
        r#"<h2 class="lh">2026년 11월</h2>"#,
        r#"href="/ledger/txn/4""#,
        r#"href="/ledger/txn/1""#,
        r#"name="min" value="10000""#,
    ] {
        assert!(got.contains(want), "{want}: {got}");
    }
    assert_eq!(got.matches(r#"<h2 class="lh">"#).count(), 1, "같은 달은 한 묶음");

    let none = w.body("/ledger/find?q=%EB%A7%88%ED%8A%B8&from=2026-01-01");
    assert!(none.contains("찾은 내역이 없어요") && none.contains(r#"name="q" value="마트""#), "{none}");
    assert!(!none.contains("들어온 돈"), "합이 0 인 쪽은 적지 않는다");

    let bad = w.body("/ledger/find?min=abc");
    assert!(bad.contains("칸을 확인해 주세요") && bad.contains(r#"name="min" value="abc""#), "{bad}");
}

/// 다단(2026-12-15, 12-16 고침): 2560px 에서 이 달 내역과 검토 목록이 실제로 여러 단에 놓이고(줄의 왼쪽 자리가 둘 이상) 가로로 넘치지 않는다.
/// 1440px 와 390px 폰은 한 단이다. 처음 시험은 `column-width` 값만 봐서, 폭 상한(760px) 때문에 한 단인 것을 놓쳤다.
#[test]
fn ledger_lists_flow_in_columns_on_very_wide_screens() {
    let month = &now_day()[..7];
    let many: Vec<Value> = (1..=24)
        .map(|i| {
            let mut t = txn(100 + i, "posted", "ATM", "E.FOOD", 1000 * i);
            t["date"] = json!(format!("{month}-{:02}", 1 + i / 3));
            t
        })
        .collect();
    let w = Web::start(
        routes()
            .set(format!("/ledger/txns?month={month}&limit=1000"), json!(many))
            .set("/ledger/txns?waiting=1&limit=1000", json!(many))
            .set("/ledger/review-groups", json!([])),
    );
    let mut c = Checks::new("browser_ledger_look.rs(columns)");
    let mut b = common::browser();
    for path in ["/ledger", "/ledger/review"] {
        let body = w.body(path);
        for (width, phone) in [(2560u32, false), (1440, false), (390, true)] {
            let view = if phone { View::new(width, 844).phone() } else { View::new(width, 1000) };
            let html = body.clone();
            let mut p = b.page(view, move |r: &Req| if r.navigation { Answer::html(&html, "") } else { Answer::Abort });
            p.goto(&format!("http://engram.test{path}"));
            p.wait_shown("main ul.ltxs > li");
            let got = p.eval(
                r#"(() => { const box = e => e.getBoundingClientRect(), li = [...document.querySelectorAll('ul.ltxs > li')].map(box);
  const hit = (a, b) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1;
  return {over: document.documentElement.scrollWidth - innerWidth, n: li.length, cols: new Set(li.map(r => Math.round(r.left))).size,
    inside: li.every(r => r.left >= 0 && r.right <= innerWidth + .5), overlap: li.some((a, i) => li.slice(i + 1).some(b => hit(a, b))),
    lone: [...document.querySelectorAll('.ldays > .ghead')].filter(h => Math.round(box(h).left) !== Math.round(box(h.nextElementSibling.firstElementChild).left)).length}; })()"#,
            );
            let mut a = Asserts::default();
            a.eq(
                (got["over"].clone(), got["inside"].clone(), got["overlap"].clone()),
                (json!(0), json!(true), json!(false)),
                format!("가로 넘침·겹침 없음 {got}"),
            );
            a.eq(got["lone"].clone(), json!(0), format!("날짜 머리가 첫 줄과 같은 단 {got}"));
            if width >= 1800 {
                a.ok(got["cols"].as_u64().is_some_and(|n| n >= 2), format!("아주 넓으면 실제로 여러 단 {got}"));
            } else {
                a.eq(got["cols"].clone(), json!(1), format!("좁으면 한 단 {got}"));
            }
            if width == 2560 {
                shot(&mut p, &format!("cols{}", path.replace('/', "-")));
            }
            drop(p);
            a.check(&mut c, format!("{path} {width}px"));
        }
    }
}
