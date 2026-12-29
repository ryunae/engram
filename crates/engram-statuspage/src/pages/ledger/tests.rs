use super::*;

#[test]
fn inbox_time_shows_hour_and_minute() {
    assert_eq!(hour_min("08:30:00"), "08:30");
    assert_eq!(hour_min("08:30"), "08:30");
    assert_eq!(hour_min(""), "");
    assert_eq!(hour_min("오전 8시"), "오전 8시");
}

fn j(s: &str) -> Value {
    json::loads(s).unwrap()
}

const ACCOUNTS: &str = r#"[{"code": "BANK-A", "name": "토스 통장", "type": "asset"}, {"code": "CARD-H", "name": "현대카드", "type": "liability"},
        {"code": "EXP.FOOD", "name": "식비", "type": "expense"}, {"code": "EXP.MIGRATE.HOLD", "name": "이관 보류", "type": "expense"},
        {"code": "INC.SALES", "name": "매출", "type": "income"}]"#;
const ENTITIES: &str = r#"[{"code": "home", "name": "가구", "kind": "household", "archived": false}, {"code": "old", "name": "옛", "kind": "business", "archived": true}]"#;

fn txn(id: i64, state: &str, review: &str, lines: &str) -> String {
    format!(
        r#"{{"id": {id}, "date": "2026-11-03", "time": null, "memo": "커피", "counterparty": "", "state": "{state}", "review": "{review}", "version": 2, "lines": {lines}, "receipts": []}}"#
    )
}

#[test]
fn money_format() {
    assert_eq!((won(0), won(1234567), won(-5000), won(999)), ("0".into(), "1,234,567".into(), "-5,000".into(), "999".into()));
    assert_eq!(
        (month_add("2026-01", -1), month_add("2026-12", 1), month_add("2026-11", 0)),
        ("2025-12".into(), "2027-01".into(), "2026-11".into())
    );
}

#[test]
fn rows_read_like_a_household_book() {
    let spend = j(&txn(
        1,
        "posted",
        "confirmed",
        r#"[{"account": "BANK-A", "account_name": "토스 통장", "type": "asset", "amount": -5000}, {"account": "EXP.FOOD", "account_name": "식비", "type": "expense", "amount": 5000}]"#,
    ));
    let r = row_of(&spend).unwrap();
    assert_eq!((r.amount, r.what.as_str(), r.via.as_str(), r.transfer), (-5000, "식비", "토스 통장", false));
    let pay = j(&txn(
        2,
        "posted",
        "confirmed",
        r#"[{"account": "BANK-A", "account_name": "토스 통장", "type": "asset", "amount": -30000}, {"account": "CARD-H", "account_name": "현대카드", "type": "liability", "amount": 30000}]"#,
    ));
    let r = row_of(&pay).unwrap();
    assert_eq!((r.amount, r.via.as_str(), r.transfer), (30000, "토스 통장에서 현대카드로", true));
    let li = txn_li(&spend, "", "").unwrap();
    assert!(li.contains(r#"<span class="amt out">-5,000</span>"#) && li.contains("<b>커피</b>"), "{li}");
}

#[test]
fn review_splits_held_drafts_and_checks() {
    let waiting = j(&format!(
        "[{}, {}, {}]",
        txn(
            1,
            "draft",
            "confirmed",
            r#"[{"account": "BANK-A", "type": "asset", "amount": -1}, {"account": "EXP.FOOD", "type": "expense", "amount": 1}]"#
        ),
        txn(
            2,
            "posted",
            "needs_review",
            r#"[{"account": "BANK-A", "type": "asset", "amount": -9}, {"account": "EXP.MIGRATE.HOLD", "type": "expense", "amount": 9, "entity": "home"}]"#
        ),
        txn(
            3,
            "posted",
            "needs_review",
            r#"[{"account": "BANK-A", "type": "asset", "amount": 7}, {"account": "INC.SALES", "type": "income", "amount": -7}]"#
        )
    ));
    let html = ledger_review(&waiting, &j("[]"), &j("[]"), &j(ACCOUNTS), &j(ENTITIES)).unwrap();
    for want in [
        "가져오기 보류 <span class=\"c\">1</span>",
        "임시 저장 <span class=\"c\">1</span>",
        "개별 확인 <span class=\"c\">1</span>",
        r#"aria-current="page">검토 <span class="c">3</span>"#,
    ] {
        assert!(html.contains(want), "{want} {html}");
    }
    // 고치기 칸이 쓸 줄 자료와 판, 계정·주체 목록(보관한 주체는 빼고)
    assert!(html.contains(r#"data-id="2" data-ver="2" data-lines="[{&quot;account&quot;: &quot;BANK-A&quot;, &quot;amount&quot;: -9}, {&quot;account&quot;: &quot;EXP.MIGRATE.HOLD&quot;, &quot;amount&quot;: 9, &quot;entity&quot;: &quot;home&quot;}]""#), "{html}");
    assert!(html.contains("[&quot;home&quot;, &quot;가구&quot;]") && !html.contains("&quot;old&quot;"), "{html}");
    // 버튼에 글자 기호가 없다
    assert!(!html.contains(">+<") && !html.contains(">\u{d7}<"));
    let empty = ledger_review(&j("[]"), &j("[]"), &j("[]"), &j(ACCOUNTS), &j(ENTITIES)).unwrap();
    assert!(empty.contains("검토할 내역이 없어요"));
}

#[test]
fn review_groups_take_their_txns_and_show_the_rule() {
    let waiting = j(&format!(
        "[{}, {}]",
        txn(
            3,
            "posted",
            "needs_review",
            r#"[{"account": "BANK-A", "type": "asset", "amount": -7}, {"account": "EXP.FOOD", "type": "expense", "amount": 7}]"#
        ),
        txn(
            4,
            "posted",
            "needs_review",
            r#"[{"account": "BANK-A", "type": "asset", "amount": -5}, {"account": "EXP.FOOD", "type": "expense", "amount": 5}]"#
        )
    ));
    let groups = j(r#"[{"counterparty": "OBSIDIAN", "side": "out", "account": "EXP.FOOD", "account_name": "식비", "n": 1, "total": -7,
            "items": [{"id": 3, "version": 2, "date": "2026-11-03", "amount": -7}],
            "rule": {"pattern": "obsidian", "side": "out", "account": "INC.SALES", "entity": "home"}}]"#);
    let rules = j(
        r#"[{"pattern": "obsidian", "side": "out", "account": "INC.SALES", "account_name": "매출", "entity": "home", "entity_name": "가구"}]"#,
    );
    let html = ledger_review(&waiting, &groups, &rules, &j(ACCOUNTS), &j(ENTITIES)).unwrap();
    for want in [
        "거래처별 분류 <span class=\"c\">1</span>",
        "개별 확인 <span class=\"c\">1</span>",
        r#"data-items="[{&quot;id&quot;: 3, &quot;version&quot;: 2}]" data-side="out""#,
        "규칙 제안",
        r#"<option value="INC.SALES" selected>매출</option>"#,
        r#"<option value="home" selected>가구</option>"#,
        r#"name="save" checked"#,
        r#"value="obsidian""#,
        r#"data-pattern="obsidian" data-side="out""#,
    ] {
        assert!(html.contains(want), "{want} {html}");
    }
    // 묶음 거래는 묶음 안에만, 보류 계정은 고르기 칸에 없다
    assert_eq!(html.matches(r#"data-id="3""#).count(), 1, "{html}");
    assert!(!html.contains(r#"<option value="EXP.MIGRATE.HOLD""#));
}

/// 계정이 하나도 없으면 입력 칸 대신 시작 세트 단추 하나만 둔다.
#[test]
fn home_without_accounts_offers_the_starter() {
    let none = j(r#"{"total": null, "drafts": 0}"#);
    let html = ledger_home("2026-12", Date::of("2026-12-06").unwrap(), &j("[]"), &none, &none, &j("[]"), &j("[]"), 0).unwrap();
    assert!(html.contains(r#"<button type="button" class="pri" data-act="starter">시작 세트 만들기</button>"#), "{html}");
    assert!(html.contains("식비, 카페") && !html.contains("form class=\"ladd"), "{html}");
    let archived = j(r#"[{"code": "A", "name": "옛 통장", "type": "asset", "archived": true}]"#);
    let html = ledger_home("2026-12", Date::of("2026-12-06").unwrap(), &j("[]"), &none, &none, &archived, &j("[]"), 0).unwrap();
    assert!(html.contains("data-act=\"starter\""), "보관한 계정만 있으면 아직 시작 전이다");
    let html = ledger_home("2026-12", Date::of("2026-12-06").unwrap(), &j("[]"), &none, &none, &j(ACCOUNTS), &j(ENTITIES), 0).unwrap();
    assert!(!html.contains("data-act=\"starter\"") && html.contains("form class=\"ladd"), "{html}");
}

/// 요약 칸마다 지난달과 견준 한 줄. 이번 달은 지난달의 같은 날까지와 견준다고 적는다.
#[test]
fn home_totals_compare_with_last_month() {
    let pnl = j(r#"{"total": {"income": 3000000, "expense": 2166700, "net": 833300}, "drafts": 0}"#);
    let prev = j(r#"{"total": {"income": 3000000, "expense": 2500200, "net": 499800}}"#);
    let home = |month: &str, prev: &Value| {
        ledger_home(month, Date::of("2026-11-30").unwrap(), &j("[]"), &pnl, prev, &j(ACCOUNTS), &j(ENTITIES), 0).unwrap()
    };
    let past = home("2026-10", &prev);
    for want in [
        r#"<b class="amt in">3,000,000</b><small class="lvs"><span>9월과 같음</span></small>"#,
        r#"<b class="amt out">2,166,700</b><small class="lvs"><span>9월보다</span> <span>333,500 적음</span></small>"#,
        r#"<b class="amt">833,300</b><small class="lvs"><span>9월보다</span> <span>333,500 많음</span></small>"#,
    ] {
        assert!(past.contains(want), "{want} {past}");
    }
    assert!(home("2026-11", &prev).contains(r#"<small class="lvs"><span>10월 이맘때보다</span> <span>333,500 적음</span></small>"#));
    assert!(
        home("2026-01", &prev).contains(r#"<small class="lvs"><span>12월보다</span> <span>333,500 적음</span></small>"#),
        "해가 바뀌어도 달 이름"
    );
    let none = j(r#"{"total": {"income": 0, "expense": 0, "net": 0}}"#);
    assert!(!home("2026-10", &none).contains("lvs"), "지난달에 수입도 지출도 없으면 적지 않는다");
}

#[test]
fn home_form_hides_hold_accounts() {
    let pnl = j(r#"{"total": {"income": 7, "expense": 5000, "net": -4993}, "drafts": 0}"#);
    let html = ledger_home("2026-11", Date::of("2026-11-30").unwrap(), &j("[]"), &pnl, &j("{}"), &j(ACCOUNTS), &j(ENTITIES), 2).unwrap();
    assert!(!html.contains("lvs"), "지난달 값이 없으면 견주지 않는다: {html}");
    assert!(html.contains(r#"value="2026-11-30""#) && html.contains("검토할 내역 2건"), "{html}");
    assert!(!html.contains(r#"<option value="EXP.MIGRATE.HOLD""#), "보류 계정은 고르는 칸에 없다");
    assert!(html.contains(r#"href="/ledger?month=2026-10""#) && html.contains("2026년 11월"));
    assert!(html.contains(r#"<b class="amt out">5,000</b>"#), "{html}");
    assert!(html.contains(r#"data-go="ladd">내역 추가</button>"#) && html.contains(r#"<form class="ladd card" id="ladd""#), "{html}");
}

#[test]
fn report_draws_month_bars_and_category_shares() {
    assert_eq!((nice_top(4_211_000), nice_top(10), nice_top(7)), (5_000_000, 10, 10));
    assert_eq!((tick(2_500_000), tick(2_500)), ("250만".to_owned(), "2,500".to_owned()));
    let pnl = j(r#"{"total": {"net": 3000000, "income": 5000000, "expense": 2000000}, "drafts": 0,
            "months": [{"month": "2026-01", "income": 0, "expense": 0, "net": 0}, {"month": "2026-05", "income": 5000000, "expense": 2000000, "net": 3000000}],
            "accounts": [{"name": "매출", "type": "income", "total": 5000000}, {"name": "식비", "type": "expense", "total": 500000},
            {"name": "월세", "type": "expense", "total": 1499000}, {"name": "기타", "type": "expense", "total": 1000}]}"#);
    let vat = j(r#"{"periods": [], "vat_accounts": {"input": null}}"#);
    let html = ledger_report(2026, "", &pnl, &j(r#"{"rows": []}"#), &vat, &j("[]"), 0).unwrap();
    // 5월 자리(x 80부터)에 수입은 눈금 맨 위까지, 지출은 40
    assert!(html.contains(r#"<rect class="in" x="82.5" y="0" width="7" height="100"><title>5월 수입 5,000,000</title></rect>"#), "{html}");
    assert!(html.contains(r#"<rect class="out" x="90.5" y="60" width="7" height="40"><title>5월 지출 2,000,000</title></rect>"#), "{html}");
    assert!(
        html.contains("<span>500만</span><span>250만</span><span>0</span>") && html.contains("수입이 가장 큰 달은 5월 5,000,000"),
        "{html}"
    );
    assert_eq!(html.matches("<title>").count(), 2, "0 인 달은 그리지 않는다");
    // 분류는 지출이 먼저, 큰 것부터, 비중은 지출 합에 견준다
    assert!(html.contains("<caption>지출 2,000,000</caption>") && html.contains("<caption>수입 5,000,000</caption>"), "{html}");
    let at = |t: &str| html.find(t).unwrap();
    assert!(at("월세") < at("식비") && at("식비") < at("기타") && at("기타") < at("<caption>수입"), "{html}");
    assert!(html.contains(r#"<td class="num">1,499,000</td><td class="num">74%</td>"#) && html.contains("1% 미만"), "{html}");
    assert!(
        html.contains(r#"<th scope="row"><span class="n">월세</span><svg class="gauge""#) && html.contains(r#"<th scope="col">달</th>"#),
        "{html}"
    );
    let none = j(r#"{"total": null, "drafts": 0, "months": [], "accounts": []}"#);
    let html = ledger_report(2026, "", &none, &j(r#"{"rows": []}"#), &vat, &j("[]"), 0).unwrap();
    assert!(!html.contains("lchart") && html.contains("확정한 내역이 없어요"), "{html}");
}

#[test]
fn close_and_balances() {
    let periods =
        j(r#"[{"month": "2026-11", "status": "open", "intact": null}, {"month": "2026-10", "status": "locked", "intact": false}]"#);
    let check = j(
        r#"{"month": "2026-11", "locked": false, "drafts": 1, "needs_review": 0, "missing_receipts": 0, "balance_mismatch": [], "ok": false}"#,
    );
    let html = ledger_close("2026-11", &periods, &check, &j(r#"{"ok": true}"#), true, 1).unwrap();
    assert!(html.contains("2026년 11월 마감<") && html.contains(" disabled>") && html.contains("마감 뒤 변경됨"), "{html}");
    // 상태는 색 말고 글과 아이콘으로도 읽힌다
    assert!(
        html.contains(r#"<span class="lbad">1건 정리 필요</span>"#) && html.contains(r##"<use href="#i-check"/></svg>없음"##),
        "{html}"
    );
    assert!(html.contains("처리하면 마감할 수 있어요") && !html.contains("빨간"), "{html}");
    // 검사는 통과해도 확정한 내역이 없는 달은 마감 단추를 끈다
    let clean = j(
        r#"{"month": "2026-12", "locked": false, "drafts": 0, "needs_review": 0, "missing_receipts": 0, "balance_mismatch": [], "ok": true}"#,
    );
    let html = ledger_close("2026-12", &periods, &clean, &j(r#"{"ok": true}"#), false, 0).unwrap();
    assert!(html.contains(" disabled>2026년 12월 마감<") && html.contains("이 달에는 내역이 없어요"), "{html}");
    let html = ledger_close("2026-12", &periods, &clean, &j(r#"{"ok": true}"#), true, 0).unwrap();
    assert!(html.contains(r#"class="pri">2026년 12월 마감<"#) && !html.contains("내역이 없어요"), "{html}");
    let rows = j(
        r#"[{"code": "BANK-A", "name": "토스 통장", "type": "asset", "now": 3480355, "checked": {"as_of": "2026-10-28", "balance": 5852424, "ledger": 3480355}}]"#,
    );
    let html = ledger_balances(&rows, Date::of("2026-11-30").unwrap(), 0).unwrap();
    assert!(html.contains("차이 2,372,069") && html.contains(r#"data-account="BANK-A""#), "{html}");
    assert!(!html.contains("확인 필요"), "0 이상인 자산에는 딱지가 없다");
    let rows = j(r#"[{"code": "BANK-B", "name": "시험 통장", "type": "asset", "now": -1000, "checked": null},
                {"code": "CARD-B", "name": "시험 카드", "type": "liability", "now": -2000, "checked": null}]"#);
    let html = ledger_balances(&rows, Date::of("2026-11-30").unwrap(), 0).unwrap();
    assert_eq!(html.matches(r#"<small>자산<span class="lbadge warn">확인 필요</span></small>"#).count(), 1, "{html}");
    assert_eq!(html.matches("자산인데 잔액이 0보다 작아요").count(), 1, "부채는 음수여도 딱지가 없다: {html}");
}

#[test]
fn accounts_page_groups_by_kind_and_keeps_archived_apart() {
    let accounts =
        j(r#"[{"code": "BANK-A", "name": "토스 통장", "type": "asset", "institution": "토스뱅크", "lines": 1200, "archived": false},
            {"code": "VAT-IN", "name": "부가세대급금", "type": "asset", "vat": "input", "lines": 0, "archived": false},
            {"code": "EXP.FOOD", "name": "식비", "type": "expense", "lines": 3, "archived": false},
            {"code": "EXP.OLD", "name": "옛 분류", "type": "expense", "lines": 0, "archived": true}]"#);
    let ents = j(r#"[{"code": "home", "name": "개인", "kind": "household", "archived": false},
            {"code": "biz", "name": "카페", "kind": "business", "archived": false}, {"code": "old", "name": "닫은 가게", "kind": "business", "archived": true}]"#);
    let html = ledger_accounts(&accounts, &ents, 4).unwrap();
    assert!(html.contains(r#"href="/ledger/accounts" class="on""#), "{html}");
    // 종류 차례: 지출이 자산보다 먼저
    assert!(html.find("<h2>지출").unwrap() < html.find("<h2>자산").unwrap(), "{html}");
    assert!(html.contains("토스뱅크") && html.contains("사용 1,200회") && html.contains(">부가세대급금</span>"), "{html}");
    assert!(html.contains("보관한 계정 <span class=\"c\">1</span>") && html.contains("옛 분류"), "{html}");
    assert!(html.contains(r#"<form class="laccnew card""#) && html.contains(r#"<button type="submit" class="pri">추가</button>"#));
    assert!(html.contains(r#"&quot;archived&quot;: true"#), "보관 여부를 수정 칸에 넘긴다");
    // 개인/사업 목록과 추가 칸. 종류는 화면 말로, 보관한 것은 빼고
    assert!(
        html.contains("<b>카페</b><small>사업</small>") && html.contains("<b>개인</b><small>개인</small>") && !html.contains("닫은 가게"),
        "{html}"
    );
    assert!(html.contains(r#"<form class="lentnew""#) && html.contains(r#"<option value="business">사업</option>"#), "{html}");
    let empty = ledger_accounts(&j("[]"), &j("[]"), 0).unwrap();
    assert!(empty.contains("계정이 없어요") && empty.contains("시작 세트"), "{empty}");
}
