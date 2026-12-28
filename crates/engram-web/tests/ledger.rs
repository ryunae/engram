//! 회계 첫 묶음: 받은 내역(`/ledger/inbox`)과 월 마감(`/ledger/close`), 메뉴의 회계 칸, 쓰기(확정, 같은 거래, 제외, 연결,
//! 한 번에 확정과 취소, 마감과 마감 취소). 둘째 묶음: 검토(`/ledger/review`), 거래 하나(`/ledger/txn/N`, 고치기, 취소, 영수증),
//! 잔액(`/ledger/balances`). 셋째 묶음: 내역(`/ledger/txns`, 내역 추가), 통계(`/ledger/report`), 찾기(`/ledger/find`).
//! 사람은 serve 문의 사람 기기(phone), 봇은 토큰으로 보낸다. 장부 자료는 지어낸 것이다.

mod common;

use common::ledger::*;
use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::Value;

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn get_json(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    r.json()["blocks"][0].clone()
}

fn post(port: u16, path: &str, body: &str) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), &served_form())
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

fn sent(calls: &Calls, path: &str) -> Vec<Value> {
    calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "POST" && p == path).map(|(_, _, _, b)| b.clone()).collect()
}

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
}

fn check<'a>(close: &'a Value, code: &str) -> &'a Value {
    close["checks"].as_array().unwrap().iter().find(|c| c["code"] == code).unwrap_or_else(|| panic!("점검 {code} 없음: {close}"))
}

#[test]
fn ledger_is_for_the_owner_side_only() {
    let (api, seen, _) = ledger_api();
    let s = site(&api.url(), "");
    // 사람 기기: 읽고 쓰는 양식이 있다. 메뉴의 회계 칸은 바깥 모듈 칸보다 앞이고 지금 열렸다
    let r = get(s.served, "/ledger/inbox");
    assert_eq!(r.status, 200, "{}", r.text());
    let html = r.text();
    assert!(html.contains("data-role=\"ledger\" data-code=\"inbox\""), "{html}");
    assert!(html.contains("href=\"/ledger/inbox\" data-role=\"tab\" data-module=\"ledger\" aria-current=\"page\""), "{html}");
    assert!(html.contains("data-action=\"ledger_auto\""));
    // 장부는 주인 토큰으로 읽는다
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .filter(|(p, _)| p.starts_with("/ledger/"))
            .all(|(_, a)| a.as_deref() == Some(&format!("Bearer {OWNER_TOKEN}")[..]))
    );
    // 다른 화면에도 회계 칸이 있다(지금 화면 자료는 공용 가짜 API 가 답한다)
    let (napi, _) = fake_api(200);
    let sn = site(&napi.url(), "");
    let now = get(sn.served, "/now").text();
    assert!(now.contains("href=\"/ledger/inbox\" data-role=\"tab\" data-module=\"ledger\""), "{now}");

    // 화면은 /ledger 를 받은 내역으로 보낸다. .json 은 받은 내역 그대로
    let r = get(s.served, "/ledger?did=ledger_skipped");
    assert_eq!((r.status, r.header("Location")), (303, Some("/ledger/inbox?did=ledger_skipped")));
    assert_eq!(get_json(s.served, "/ledger.json")["page"], "inbox");

    // 이 맥 안 문: 보기만(양식 없음)
    let html = request(s.local, "GET", "/ledger/inbox", None, &[]).text();
    assert!(html.contains("data-role=\"ledger\""), "{html}");
    assert!(!html.contains("data-action=\"ledger_"), "보기만인 문에는 회계 단추가 없다");
    let html = request(s.local, "GET", "/ledger/close", None, &[]).text();
    assert!(!html.contains("data-action=\"ledger_lock\""));

    // 봇: 사람만(봇 토큰은 API 에 넘기지 않는다), 메뉴 칸도 없다
    let before = seen.lock().unwrap().len();
    let bot = format!("Bearer {BOT_TOKEN}");
    for path in ["/ledger/inbox", "/ledger/close", "/ledger/inbox.json"] {
        let r = request(s.local, "GET", path, None, &[("Authorization", &bot), ("Accept", "application/json")]);
        assert_eq!((r.status, r.json()["blocks"][0]["code"].as_str()), (403, Some("human_only")), "{path} {}", r.text());
    }
    assert!(seen.lock().unwrap()[before..].iter().all(|(p, _)| !p.starts_with("/ledger/")));
    let r = request(
        s.local,
        "POST",
        "/ledger/inbox/auto",
        Some(b"{\"expect\": 4}"),
        &[("Authorization", &bot), ("Accept", "application/json")],
    );
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{}", r.text());

    // 확인하지 않은 기기: 승인받으러 가는 링크가 있는 거절 페이지
    let s2 = site_as(&api.url(), "", "botbox");
    let r = get(s2.served, "/ledger/inbox");
    assert_eq!(r.status, 403);
    let html = r.text();
    assert!(html.contains("기기") && html.contains("href=\"/pair\""), "{html}");

    // 설정에서 회계를 끄면 없는 주소이고 메뉴 칸도 없다. 쓰기도 API 를 부르지 않는다
    let (api3, seen3, calls3) = ledger_api();
    let s3 = site(&api3.url(), "[modules]\nenabled = [\"work\"]\n");
    assert_eq!(get(s3.served, "/ledger/inbox").status, 404);
    assert_eq!(get(s3.served, "/ledger/close").status, 404);
    let sn = site(&napi.url(), "[modules]\nenabled = [\"work\"]\n");
    let now = get(sn.served, "/now");
    assert_eq!(now.status, 200);
    assert!(!now.text().contains("data-module=\"ledger\""));
    assert_eq!(post(s3.served, "/ledger/inbox/auto", "expect=4").status, 404);
    assert!(calls3.lock().unwrap().is_empty());
    assert!(seen3.lock().unwrap().iter().all(|(p, _)| !p.starts_with("/ledger/")));
}

#[test]
fn inbox_groups_rows_like_the_old_screen() {
    let (api, _, _) = ledger_api();
    let s = site(&api.url(), "");
    let v = get_json(s.served, "/ledger/inbox.json");
    assert_eq!((v["role"].as_str(), v["page"].as_str()), (Some("ledger"), Some("inbox")));
    let i = &v["inbox"];
    // 위 요약과 한 번에 확정(건수를 함께 보낸다)
    assert_eq!(i["auto_count"], AUTO);
    assert_eq!(i["auto"]["path"], "/ledger/inbox/auto");
    assert_eq!(i["auto"]["fields"]["expect"], AUTO.to_string());
    // 결제수단 연결과 분류 짝짓기
    assert_eq!(i["instruments"][0]["label"], "새 카드");
    assert_eq!(i["category_maps"][0]["label"], "외식");
    // 확인 필요: 까닭 차례(같은 금액, 분류 모름, 결제 통로, 큰 금액, 마감한 달). 결제수단 모름은 위 연결이 맡는다
    let codes: Vec<&str> = i["check"].as_array().unwrap().iter().map(|b| b["code"].as_str().unwrap()).collect();
    assert_eq!(codes, ["same", "category", "gateway", "large", "locked"]);
    let rows = |code: &str| -> Vec<Value> {
        i["check"].as_array().unwrap().iter().find(|b| b["code"] == code).unwrap()["rows"].as_array().unwrap().clone()
    };
    // 같은 금액: 주 단추는 「같은 거래」(옛 화면의 그 거래로 잇는다), 확정은 따로
    let same = &rows("same")[0];
    assert_eq!(same["same"]["txn"], SAME_TXN.to_string());
    assert_eq!(same["same"]["href"], format!("/ledger/txn/{SAME_TXN}"), "같은 금액 거래는 새 화면 거래로");
    let names: Vec<&str> = same["actions"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["ledger_accept", "ledger_same", "ledger_skip"]);
    // 분류 모름: 제안된 분류를 미리 고르고, 같은 거래처가 둘이라 「다음에도 같은 분류」가 켜져 있다
    let cat = rows("category");
    assert_eq!(
        (cat[0]["id"].as_str(), cat[0]["account"].as_str(), cat[0]["entity"].as_str()),
        (Some("12-5"), Some("EXP.FOOD"), Some("home"))
    );
    assert!(cat.iter().all(|r| r["save"] == true && r["pattern"] == "처음 보는 가게"));
    assert!(cat[0]["meta"].as_array().unwrap().iter().any(|m| m == "점심"));
    // 결제 통로 이름은 규칙으로 남기지 않는다
    assert_eq!(rows("gateway")[0]["save"], false);
    // 마감한 달에 든 것은 제외만
    let locked = &rows("locked")[0];
    let names: Vec<&str> = locked["actions"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["ledger_skip"]);
    // 자동 분류는 분류별로, 많은 묶음부터(식비 1 구독 1 카페 1 매출 1 은 같은 수라 들어온 차례)
    let sorted: Vec<&str> = i["sorted"].as_array().unwrap().iter().map(|b| b["title"].as_str().unwrap()).collect();
    assert_eq!(sorted.len(), 4, "{sorted:?}");
    assert!(sorted.contains(&"식비") && sorted.contains(&"매출"), "분류 이름으로 묶는다(코드가 아니다) {sorted:?}");
    // 지난 묶음: 열린 달은 취소 단추, 마감한 달은 없음
    let runs = i["runs"].as_array().unwrap();
    assert_eq!(
        (runs[0]["action"]["path"].as_str(), runs[1]["action"].is_null()),
        (Some(&format!("/ledger/runs/{OLD_RUN}/undo")[..]), true)
    );
    // 고를 분류: 이관 보류, 부가세, 보관 계정은 뺀다
    let cats: Vec<&str> = i["categories"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["options"].as_array().unwrap())
        .map(|o| o["value"].as_str().unwrap())
        .collect();
    assert!(cats.contains(&"EXP.FOOD") && cats.contains(&"INC.SALES"));
    assert!(!cats.iter().any(|c| c.ends_with(".MIGRATE.HOLD") || *c == "EXP.GONE" || *c == "LIA.VAT"), "{cats:?}");
    let ents: Vec<&str> = i["entities"].as_array().unwrap().iter().map(|e| e["value"].as_str().unwrap()).collect();
    assert_eq!(ents, ["home", "cafe"]);
    // 옛 화면 링크 줄(새 화면에 아직 없는 회계 화면): 계정뿐이다
    let old: Vec<&str> = v["old"].as_array().unwrap().iter().map(|o| o["href"].as_str().unwrap()).collect();
    assert_eq!(old, ["https://old.example:8769/ledger/accounts"]);
    // 화면 칩: 받은 내역, 검토, 잔액, 마감, 내역, 통계, 찾기(지금 화면만 건수)
    let nav: Vec<&str> = v["nav"].as_array().unwrap().iter().map(|c| c["href"].as_str().unwrap()).collect();
    assert_eq!(
        nav,
        ["/ledger/inbox", "/ledger/review", "/ledger/balances", "/ledger/close", "/ledger/txns", "/ledger/report", "/ledger/find"]
    );

    // HTML: 구역, 접은 묶음, 줄 아래 양식(같은 양식의 단추마다 주소)
    let html = get(s.served, "/ledger/inbox").text();
    for sec in ["ledger-links", "ledger-maps", "ledger-waits", "ledger-sorted", "ledger-runs"] {
        assert!(html.contains(&format!("data-section=\"{sec}\"")), "{sec}");
    }
    assert!(html.contains("data-role=\"bunch\" data-code=\"same\" open"));
    // 같은 금액 줄의 주 단추는 「같은 거래」다(확정은 따로)
    assert!(html.contains("<button class=\"b p\" type=\"submit\" formaction=\"/ledger/inbox/12-4/same\" formnovalidate"), "{html}");
    assert!(html.contains("<button class=\"b\" type=\"submit\" formaction=\"/ledger/inbox/12-4/accept\""), "{html}");
    assert!(html.contains("<select name=\"category\" required"));
    assert!(html.contains("<option value=\"EXP.FOOD\" selected>식비</option>"));
    assert!(!html.contains(">EXP.FOOD<"), "계정 코드를 글로 보이지 않는다");
    assert!(html.contains("href=\"https://old.example:8769/ledger/accounts\""));
    assert!(
        !html.contains("href=\"https://old.example:8769/ledger/find\"")
            && !html.contains("href=\"https://old.example:8769/ledger/review\"")
    );
    // .md 도 같은 내용
    let md = get(s.served, "/ledger/inbox.md").text();
    assert!(md.contains("처음 보는 가게") && md.contains("POST /ledger/inbox/12-5/accept"), "{md}");
}

#[test]
fn ledger_writes_reach_the_api() {
    let (api, _, calls) = ledger_api();
    let s = site(&api.url(), "");
    // 한 번에 확정: 보여 준 건수와 주인 이름표. 알림에 건수와 그 묶음의 취소
    let r = post(s.served, "/ledger/inbox/auto", &format!("expect={AUTO}"));
    assert_eq!(location(&r), format!("/ledger/inbox?did=ledger_auto&n={AUTO}&run={NEW_RUN}"));
    let b = sent(&calls, "/ledger/inbox/auto").pop().unwrap();
    assert_eq!((b["expect"].as_i64(), b["actor"].as_str()), (Some(AUTO as i64), Some("user")));
    let html = get(s.served, &format!("/ledger/inbox?did=ledger_auto&n={AUTO}&run={NEW_RUN}")).text();
    assert!(html.contains("data-role=\"toast\" data-code=\"ledger_auto\""), "{html}");
    assert!(html.contains(&format!("action=\"/ledger/runs/{NEW_RUN}/undo\"")), "알림의 확정 취소");
    // 두 번 누르면 둘째도 첫째의 답(건수와 그 묶음의 취소)을 받는다. 다시 보내지 않는다(「건수가 바뀌었다」가 뜨지 않게)
    let n = sent(&calls, "/ledger/inbox/auto").len();
    let r = post(s.served, "/ledger/inbox/auto", &format!("expect={AUTO}"));
    assert_eq!(location(&r), format!("/ledger/inbox?did=ledger_auto&n={AUTO}&run={NEW_RUN}"));
    assert_eq!(sent(&calls, "/ledger/inbox/auto").len(), n);
    // 그사이 건수가 바뀌었으면 하나도 넣지 않았다는 알림
    let r = post(s.served, "/ledger/inbox/auto", "expect=3");
    assert_eq!(location(&r), "/ledger/inbox?say=ledger_auto_changed");
    assert!(get(s.served, "/ledger/inbox?say=ledger_auto_changed").text().contains("건수가 바뀌었습니다"));

    // 확정: 분류, 개인/사업, 다음에도 같은 분류(거래처 키워드)
    let r = post(s.served, "/ledger/inbox/12-5/accept", &format!("category=EXP.FOOD&entity=home&save=1&pattern={}", enc("처음 보는 가게")));
    assert_eq!(location(&r), "/ledger/inbox?did=ledger_rule");
    let b = sent(&calls, "/ledger/inbox/accept").pop().unwrap();
    assert_eq!(b["rows"], serde_json::json!([{"import_id": IMPORT, "row_no": 5}]));
    assert_eq!(
        (b["category"].as_str(), b["entity"].as_str(), b["pattern"].as_str()),
        (Some("EXP.FOOD"), Some("home"), Some("처음 보는 가게"))
    );
    // 끈 채로 확정하면 규칙을 남기지 않는다. 주체 없음은 빈 값
    let r = post(s.served, "/ledger/inbox/12-6/accept", "category=EXP.FOOD&entity=&pattern=x");
    assert_eq!(location(&r), "/ledger/inbox?did=ledger_accepted");
    let b = sent(&calls, "/ledger/inbox/accept").pop().unwrap();
    assert!(b.get("pattern").is_none() && b["entity"] == "");
    // 칸이 모자라면 API 를 부르지 않는다
    let n = sent(&calls, "/ledger/inbox/accept").len();
    assert_eq!(location(&post(s.served, "/ledger/inbox/12-6/accept", "category=")), "/ledger/inbox?say=ledger_need_category");
    assert_eq!(
        location(&post(s.served, "/ledger/inbox/12-6/accept", "category=EXP.FOOD&save=1&pattern=")),
        "/ledger/inbox?say=ledger_need_pattern"
    );
    assert_eq!(location(&post(s.served, "/ledger/inbox/12-6/accept", "category=EXP.OLD.MIGRATE.HOLD")), "/ledger/inbox?say=ledger_invalid");
    assert_eq!(sent(&calls, "/ledger/inbox/accept").len(), n);
    // API 거절은 회계 알림으로
    assert_eq!(location(&post(s.served, "/ledger/inbox/12-6/accept", "category=EXP.GONE")), "/ledger/inbox?say=ledger_unknown_account");
    // 줄 열쇠가 틀리면 없는 줄
    assert_eq!(location(&post(s.served, "/ledger/inbox/12-0/accept", "category=EXP.FOOD")), "/ledger/inbox?say=ledger_not_found");

    // 같은 거래, 제외
    assert_eq!(location(&post(s.served, "/ledger/inbox/12-4/same", &format!("txn={SAME_TXN}"))), "/ledger/inbox?did=ledger_same");
    assert_eq!(location(&post(s.served, "/ledger/inbox/12-8/skip", "")), "/ledger/inbox?did=ledger_skipped");
    let skips = sent(&calls, "/ledger/inbox/skip");
    assert_eq!((skips[0]["as"].as_str(), skips[0]["txn"].as_i64()), (Some("matched"), Some(SAME_TXN)));
    // 제외는 사유가 있어야 하니 비워 두면 옛 화면과 같은 사유를 남긴다
    assert_eq!((skips[1]["as"].as_str(), skips[1].get("txn"), skips[1]["reason"].as_str()), (Some("ignored"), None, Some("화면에서 제외")));
    assert_eq!(
        location(&post(s.served, "/ledger/inbox/12-8/skip", &format!("reason={}", enc("중복 결제 취소분")))),
        "/ledger/inbox?did=ledger_skipped"
    );
    assert_eq!(sent(&calls, "/ledger/inbox/skip")[2]["reason"], "중복 결제 취소분");
    assert_eq!(location(&post(s.served, "/ledger/inbox/12-99/skip", "")), "/ledger/inbox?say=ledger_not_found");

    // 결제수단 연결, 분류 짝짓기, 묶음 취소
    assert_eq!(
        location(&post(s.served, "/ledger/inbox/instrument", &format!("label={}&account=LIA.CARD.A", enc("새 카드")))),
        "/ledger/inbox?did=ledger_instrument"
    );
    assert_eq!(sent(&calls, "/ledger/instrument").pop().unwrap()["account"], "LIA.CARD.A");
    assert_eq!(
        location(&post(s.served, "/ledger/inbox/instrument", &format!("label={}&account=", enc("새 카드")))),
        "/ledger/inbox?say=ledger_need_account"
    );
    assert_eq!(
        location(&post(s.served, "/ledger/inbox/map", &format!("label={}&side=out&account=EXP.FOOD", enc("외식")))),
        "/ledger/inbox?did=ledger_map"
    );
    let m = sent(&calls, "/ledger/category-map").pop().unwrap();
    assert_eq!((m["label"].as_str(), m["side"].as_str()), (Some("외식"), Some("out")));
    assert_eq!(location(&post(s.served, "/ledger/inbox/map", "label=x&side=up&account=EXP.FOOD")), "/ledger/inbox?say=bad_form");
    assert_eq!(location(&post(s.served, &format!("/ledger/runs/{OLD_RUN}/undo"), "")), "/ledger/inbox?did=ledger_undone");
    assert_eq!(sent(&calls, "/ledger/inbox/undo").pop().unwrap()["run"], OLD_RUN);
    // 확정 취소를 두 번 눌러도 첫째의 답(「이미 정한 내역」이 아니라)
    assert_eq!(location(&post(s.served, &format!("/ledger/runs/{OLD_RUN}/undo"), "")), "/ledger/inbox?did=ledger_undone");
    assert_eq!(sent(&calls, "/ledger/inbox/undo").len(), 1);

    // .json 으로 물으면 결과를 바로 준다
    let mut h = served_form();
    h.retain(|(k, _)| *k != "Accept");
    h.push(("Accept", "application/json"));
    let r = request(s.served, "POST", "/ledger/inbox/auto", Some(format!("expect={AUTO}").as_bytes()), &h);
    let v = r.json();
    assert_eq!(
        (r.status, v["did"].as_str(), v["undo"]["path"].as_str()),
        (200, Some("ledger_auto"), Some(&format!("/ledger/runs/{NEW_RUN}/undo")[..]))
    );
    assert_eq!(v["text"], format!("{AUTO}건 확정했습니다."));
    let r = request(s.served, "POST", "/ledger/inbox/12-6/accept", Some(b"category="), &h);
    assert_eq!((r.status, r.json()["error"].as_str()), (400, Some("ledger_need_category")));

    // 이 맥 안 문은 보기만
    let r = request(
        s.local,
        "POST",
        "/ledger/inbox/auto",
        Some(b"expect=4"),
        &[("Content-Type", "application/x-www-form-urlencoded"), ("Accept", "application/json")],
    );
    assert_eq!(r.status, 403, "{}", r.text());
}

#[test]
fn close_shows_what_blocks_and_where_to_fix_it() {
    let (api, _, _) = ledger_api();
    let s = site(&api.url(), "");
    // 달을 고르지 않으면 이번 달 전의 가장 옛 열린 달(다음에 마감할 달)
    let v = get_json(s.served, "/ledger/close.json");
    let c = &v["close"];
    assert_eq!((c["month"].as_str(), c["label"].as_str()), (Some(CLEAN), Some("2026년 10월")));
    assert_eq!((c["ok"].as_bool(), c["action"]["path"].as_str()), (Some(true), Some("/ledger/months/2026-10/lock")));
    assert!(c["checks"].as_array().unwrap().iter().all(|k| k["bad"] == false));
    assert_eq!(c["notes"][0]["code"], "auto", "자동 확정 건수는 알아 둘 것");
    assert_eq!(c["integrity"], true);
    // 달 칩: 12개 보이고 나머지는 접힌다(json 은 모두). 마감 뒤 변경된 달은 따로 표시
    let months = c["months"].as_array().unwrap();
    assert_eq!(months.len(), 14);
    assert!(months.iter().any(|m| m["code"] == "changed" && m["label"] == "2026년 8월 | 마감 뒤 변경됨"), "{months:?}");
    let html = get(s.served, "/ledger/close").text();
    assert!(html.contains("data-role=\"bunch\" data-code=\"older\""), "지난 달 더보기");
    assert!(html.contains("data-action=\"ledger_lock\""));

    // 막힌 달: 막는 것마다 수와 푸는 곳(새 화면 검토, 거래, 잔액). 영수증 없는 사업 비용은 거래마다 그 거래로
    let v = get_json(s.served, &format!("/ledger/close.json?month={BLOCKED}"));
    let c = &v["close"];
    assert_eq!((c["ok"].as_bool(), c["action"].is_null()), (Some(false), true));
    assert!(c["why"].as_str().unwrap().contains("막는 것"));
    let drafts = check(c, "drafts");
    assert_eq!((drafts["count"].as_i64(), drafts["fix"]["href"].as_str()), (Some(1), Some("/ledger/review")));
    assert_eq!(check(c, "needs_review")["bad"], false);
    let rc = check(c, "missing_receipts");
    assert_eq!(rc["count"], 2);
    let lines: Vec<&str> = rc["lines"].as_array().unwrap().iter().map(|l| l["href"].as_str().unwrap()).collect();
    assert_eq!(lines, ["/ledger/txn/7001", "/ledger/txn/7002"]);
    assert!(rc["lines"][1]["text"].as_str().unwrap().contains("거래처 없음") || rc["lines"][1]["text"].as_str().unwrap().contains("11.12"));
    let bal = check(c, "balance_mismatch");
    assert_eq!((bal["count"].as_i64(), bal["fix"]["href"].as_str()), (Some(1), Some("/ledger/balances")));
    assert!(bal["lines"][0]["text"].as_str().unwrap().contains("생활 통장"));
    // 남은 받은 내역은 새 화면 받은 내역으로
    let inbox = c["notes"].as_array().unwrap().iter().find(|n| n["code"] == "inbox_new").unwrap();
    assert_eq!(inbox["fix"]["href"], "/ledger/inbox");
    // HTML: 막는 줄은 경고 표시, 마감 단추는 누를 수 없다
    let html = get(s.served, &format!("/ledger/close?month={BLOCKED}")).text();
    assert!(html.contains("data-role=\"ledger-check\" data-code=\"missing_receipts\" data-count=\"2\""), "{html}");
    assert!(html.contains("href=\"/ledger/txn/7001\""));
    assert!(!html.contains("https://old.example:8769/ledger/txn/"), "막는 것은 모두 새 화면에서 푼다");
    assert!(html.contains("disabled data-role=\"action\" data-action=\"ledger_lock\""));

    // 마감한 달: 마감 취소(사유 칸)
    let v = get_json(s.served, &format!("/ledger/close.json?month={LOCKED}"));
    assert_eq!((v["close"]["locked"].as_bool(), v["close"]["action"]["name"].as_str()), (Some(true), Some("ledger_unlock")));
    let html = get(s.served, &format!("/ledger/close?month={LOCKED}")).text();
    assert!(html.contains("name=\"reason\"") && html.contains("required"), "{html}");

    // .md
    let md = get(s.served, &format!("/ledger/close.md?month={BLOCKED}")).text();
    assert!(md.contains("영수증 없는 사업 비용") && md.contains("/ledger/txn/7001"), "{md}");
}

#[test]
fn lock_and_unlock_a_month() {
    let (api, _, calls) = ledger_api();
    let s = site(&api.url(), "");
    let r = post(s.served, &format!("/ledger/months/{CLEAN}/lock"), "");
    assert_eq!(location(&r), format!("/ledger/close?month={CLEAN}&did=ledger_locked"));
    let b = sent(&calls, "/ledger/lock").pop().unwrap();
    assert_eq!((b["month"].as_str(), b["actor"].as_str()), (Some(CLEAN), Some("user")));
    let html = get(s.served, &format!("/ledger/close?month={CLEAN}&did=ledger_locked")).text();
    assert!(html.contains("2026년 10월을 마감했습니다."), "{html}");
    // 그사이 막는 것이 생겼으면 API 가 막는다
    let r = post(s.served, &format!("/ledger/months/{BLOCKED}/lock"), "");
    assert_eq!(location(&r), format!("/ledger/close?month={BLOCKED}&say=ledger_lock_blocked"));
    // 마감 취소는 사유가 꼭 있다
    let r = post(s.served, &format!("/ledger/months/{LOCKED}/unlock"), "reason=");
    assert_eq!(location(&r), format!("/ledger/close?month={LOCKED}&say=ledger_need_reason"));
    assert!(sent(&calls, "/ledger/unlock").is_empty());
    let r = post(s.served, &format!("/ledger/months/{LOCKED}/unlock"), &format!("reason={}", enc("영수증 다시 붙이기")));
    assert_eq!(location(&r), format!("/ledger/close?month={LOCKED}&did=ledger_unlocked"));
    assert_eq!(sent(&calls, "/ledger/unlock").pop().unwrap()["reason"], "영수증 다시 붙이기");
    // 달 모양이 아니면 없는 주소
    let r = post(s.served, "/ledger/months/2026-13/lock", "");
    assert_eq!(location(&r), "/ledger/close?say=not_found");
}

fn names(acts: &Value) -> Vec<&str> {
    acts.as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect()
}

fn ids(rows: &Value) -> Vec<&str> {
    rows.as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect()
}

#[test]
fn review_sorts_waiting_txns_like_the_old_screen() {
    let (api, _, _) = ledger_api();
    let s = site(&api.url(), "");
    let v = get_json(s.served, "/ledger/review.json");
    assert_eq!(v["page"], "review");
    let nav = v["nav"].as_array().unwrap();
    assert!(nav.iter().any(|c| c["href"] == "/ledger/review" && c["here"] == true && c["count"] == 8), "{nav:?}");
    let r = &v["review"];
    // 위 요약: 기다리는 것 8, 임시 저장 2, 묶음 4, 하나씩 1, 이관 보류 1
    let sum: Vec<String> = r["sum"].as_array().unwrap().iter().map(|p| format!("{} {}", p["label"], p["value"])).collect();
    assert_eq!(sum.len(), 5, "{sum:?}");
    // 임시 저장: 줄마다 확정과 삭제(판), 둘 이상이면 모두 확정(번호를 모두 싣는다)
    assert_eq!(ids(&r["drafts"]), [DRAFT.to_string(), DRAFT2.to_string()]);
    let d = &r["drafts"][0];
    assert_eq!(names(&d["actions"]), ["ledger_post", "ledger_discard"]);
    assert_eq!(d["actions"][0]["fields"]["id"], DRAFT.to_string());
    assert_eq!(
        (d["actions"][1]["path"].as_str(), d["actions"][1]["fields"]["v"].as_str()),
        (Some(&format!("/ledger/txn/{DRAFT}/discard")[..]), Some("1"))
    );
    assert_eq!(d["href"], format!("/ledger/txn/{DRAFT}"));
    assert_eq!(r["drafts"][1]["title"], "현금 영수증", "거래처가 없으면 메모");
    assert_eq!(r["post_all"]["fields"]["id"], serde_json::json!([DRAFT.to_string(), DRAFT2.to_string()]));
    // 묶음: 큰 것부터. 규칙이 있으면 그 분류를 미리 고르고 「다음에도 같은 분류」가 켜져 있다
    let g = r["groups"].as_array().unwrap();
    assert_eq!(g.len(), 2);
    assert_eq!((g[0]["title"].as_str(), g[0]["count"].as_i64(), g[0]["total"].as_i64()), (Some("구독 서비스"), Some(3), Some(-29_700)));
    assert_eq!(
        (g[0]["account"].as_str(), g[0]["entity"].as_str(), g[0]["save"].as_bool(), g[0]["pattern"].as_str()),
        (Some("EXP.SUBS"), Some("home"), Some(true), Some("구독"))
    );
    assert!(g[0]["hint"].as_str().unwrap().contains("구독"));
    assert_eq!(g[0]["items"], serde_json::json!(["7203-1", "7202-1", "7201-1"]));
    assert_eq!(names(&g[0]["actions"]), ["ledger_reclass", "ledger_confirm"], "앱에서 들어온 거래라 확인 못 함은 없다");
    assert_eq!(g[0]["actions"][0]["fields"]["it"], serde_json::json!(["7203-1", "7202-1", "7201-1"]));
    assert_eq!(g[0]["actions"][0]["fields"]["side"], "out");
    // 규칙 없는 묶음: 개인/사업은 그대로, 거래처 이름이 규칙 글. 시트에서 가져온 거래만이면 확인 못 함도
    assert_eq!((g[1]["entity"].as_str(), g[1]["save"].as_bool(), g[1]["pattern"].as_str()), (Some("="), Some(false), Some("동네 마트")));
    assert_eq!(names(&g[1]["actions"]), ["ledger_reclass", "ledger_confirm", "ledger_unverified"]);
    assert_eq!(g[1]["items"], serde_json::json!([format!("{MART}-2")]));
    assert_eq!(ids(&g[1]["rows"]), [MART.to_string()]);
    // 이관 보류(고쳐야 함, 확인 못 함 없음)와 묶지 못한 거래
    assert_eq!(ids(&r["held"]), [HELD.to_string()]);
    assert_eq!(names(&r["held"][0]["actions"]), ["ledger_review"]);
    assert_eq!(ids(&r["singles"]), [SPLIT.to_string()]);
    assert_eq!(r["singles"][0]["note"], serde_json::json!(["카페 재료 | 가게", "식비 | 개인"]));
    // 규칙: 줄마다 삭제
    let rules = r["rules"].as_array().unwrap();
    assert_eq!((rules[0]["pattern"].as_str(), rules[0]["what"].as_str()), (Some("구독"), Some("구독 | 개인")));
    assert_eq!(rules[1]["action"]["fields"]["side"], "in");

    // HTML: 구역, 묶음 양식(같은 양식의 단추마다 주소), 거래 보기 링크
    let html = get(s.served, "/ledger/review").text();
    for sec in ["ledger-drafts", "ledger-held", "ledger-groups", "ledger-singles", "ledger-rules"] {
        assert!(html.contains(&format!("data-section=\"{sec}\"")), "{sec}");
    }
    assert!(html.contains("data-role=\"ledger-group-form\" data-side=\"out\""), "{html}");
    assert!(html.contains("<input type=\"hidden\" name=\"it\" value=\"7203-1\">"), "{html}");
    assert!(html.contains("formaction=\"/ledger/review/confirm\""), "{html}");
    assert!(html.contains("3건 모두 확인"));
    assert!(html.contains("2건 모두 확정"));
    assert!(html.contains(&format!("href=\"/ledger/txn/{SPLIT}\"")));
    assert!(!html.contains(">EXP.SUBS<"), "계정 코드를 글로 보이지 않는다");
    // .md
    let md = get(s.served, "/ledger/review.md").text();
    assert!(md.contains("구독 서비스") && md.contains("POST /ledger/review/reclass"), "{md}");

    // 보기만인 문에는 단추가 없고 봇은 거절
    let html = request(s.local, "GET", "/ledger/review", None, &[]).text();
    assert!(html.contains("data-code=\"review\"") && !html.contains("data-action=\"ledger_"), "{html}");
    let bot = format!("Bearer {BOT_TOKEN}");
    for path in ["/ledger/review", "/ledger/balances", "/ledger/txn/7001"] {
        let r = request(s.local, "GET", path, None, &[("Authorization", &bot), ("Accept", "application/json")]);
        assert_eq!(r.status, 403, "{path}");
    }
}

#[test]
fn review_writes_reach_the_api() {
    let (api, _, calls) = ledger_api();
    let s = site(&api.url(), "");
    // 확정(하나, 모두), 거래 화면에서 했으면 그 거래로
    assert_eq!(location(&post(s.served, "/ledger/review/post", &format!("id={DRAFT}"))), "/ledger/review?did=ledger_posted&n=1");
    assert_eq!(
        location(&post(s.served, "/ledger/review/post", &format!("id={DRAFT}&id={DRAFT2}"))),
        "/ledger/review?did=ledger_posted&n=2"
    );
    let b = sent(&calls, "/ledger/post").pop().unwrap();
    assert_eq!((b["ids"].clone(), b["actor"].as_str()), (serde_json::json!([DRAFT, DRAFT2]), Some("user")));
    assert_eq!(
        location(&post(s.served, "/ledger/review/post", &format!("id={DRAFT}&back=txn"))),
        format!("/ledger/txn/{DRAFT}?did=ledger_posted&n=1")
    );
    assert!(get(s.served, "/ledger/review?did=ledger_posted&n=2").text().contains("2건 확정했습니다."));
    // 확정이 아닌 거래를 섞으면 API 가 거절
    assert_eq!(location(&post(s.served, "/ledger/review/post", &format!("id={MART}"))), "/ledger/review?say=ledger_not_draft");
    assert_eq!(location(&post(s.served, "/ledger/review/post", "id=x")), "/ledger/review?say=bad_form");

    // 삭제: 판과 사유(옛 화면과 같은 글)
    assert_eq!(location(&post(s.served, &format!("/ledger/txn/{DRAFT}/discard"), "v=1")), "/ledger/review?did=ledger_discarded");
    let b = sent(&calls, "/ledger/draft/discard").pop().unwrap();
    assert_eq!((b["id"].as_i64(), b["expected_version"].as_i64(), b["reason"].as_str()), (Some(DRAFT), Some(1), Some("화면에서 버림")));
    // 그사이 바뀐 거래는 「다시 읽어 주세요」
    assert_eq!(location(&post(s.served, &format!("/ledger/txn/{DRAFT}/discard"), "v=9")), "/ledger/review?say=ledger_version_changed");
    assert!(get(s.served, "/ledger/review?say=ledger_version_changed").text().contains("data-role=\"toast\""));

    // 확인, 확인 못 함(시트에서 가져온 거래만), 검토 필요로 표시(거래 화면)
    assert_eq!(
        location(&post(s.served, &format!("/ledger/txn/{}/review", SUBS[0]), "v=1&review=confirmed")),
        "/ledger/review?did=ledger_reviewed"
    );
    assert_eq!(sent(&calls, "/ledger/review").pop().unwrap()["review"], "confirmed");
    // 같은 판의 같은 검토를 두 번 누르면 둘째도 첫째의 답(「그사이 거래가 바뀌었다」가 아니라)
    let n = sent(&calls, "/ledger/review").len();
    assert_eq!(
        location(&post(s.served, &format!("/ledger/txn/{}/review", SUBS[0]), "v=1&review=confirmed")),
        "/ledger/review?did=ledger_reviewed"
    );
    assert_eq!(sent(&calls, "/ledger/review").len(), n);
    assert_eq!(
        location(&post(s.served, &format!("/ledger/txn/{MART}/review"), "v=2&review=unverified")),
        "/ledger/review?did=ledger_unverified"
    );
    assert_eq!(
        location(&post(s.served, &format!("/ledger/txn/{}/review", SUBS[0]), "v=1&review=unverified")),
        "/ledger/review?say=ledger_not_migrated"
    );
    assert_eq!(
        location(&post(s.served, "/ledger/txn/7001/review", "v=1&review=needs_review&back=txn")),
        "/ledger/txn/7001?did=ledger_marked"
    );
    assert_eq!(location(&post(s.served, "/ledger/txn/7001/review", "v=1&review=maybe")), "/ledger/review?say=bad_form");

    // 묶음 일괄 수정: 거래(번호-판), 분류, 개인/사업(그대로면 안 보냄, 비우면 없음), 규칙 글
    let its = "it=7203-1&it=7202-1&it=7201-1";
    let r = post(s.served, "/ledger/review/reclass", &format!("{its}&side=out&category=EXP.FOOD&entity=%3D&pattern={}", enc("구독")));
    assert_eq!(location(&r), "/ledger/review?did=ledger_reclassed&n=3");
    let b = sent(&calls, "/ledger/reclass").pop().unwrap();
    assert_eq!(b["items"], serde_json::json!([{"id": 7203, "version": 1}, {"id": 7202, "version": 1}, {"id": 7201, "version": 1}]));
    assert_eq!((b["account"].as_str(), b.get("entity"), b.get("pattern")), (Some("EXP.FOOD"), None, None));
    let r = post(s.served, "/ledger/review/reclass", &format!("{its}&category=EXP.SUBS&entity=&save=1&pattern={}", enc("구독")));
    assert_eq!(location(&r), "/ledger/review?did=ledger_reclass_rule&n=3");
    let b = sent(&calls, "/ledger/reclass").pop().unwrap();
    assert_eq!((b["entity"].clone(), b["pattern"].as_str()), (Value::Null, Some("구독")));
    assert_eq!(location(&post(s.served, "/ledger/review/reclass", &format!("{its}&category="))), "/ledger/review?say=ledger_need_category");
    assert_eq!(
        location(&post(s.served, "/ledger/review/reclass", &format!("{its}&category=EXP.FOOD&save=1&pattern="))),
        "/ledger/review?say=ledger_need_pattern"
    );
    assert_eq!(location(&post(s.served, "/ledger/review/reclass", "category=EXP.FOOD")), "/ledger/review?say=ledger_need_items");
    assert_eq!(
        location(&post(s.served, "/ledger/review/reclass", &format!("{its}&category=EXP.GONE"))),
        "/ledger/review?say=ledger_unknown_account"
    );
    // 묶음 모두 확인, 확인 못 함
    assert_eq!(location(&post(s.served, "/ledger/review/confirm", its)), "/ledger/review?did=ledger_confirmed&n=3");
    assert!(sent(&calls, "/ledger/reclass").pop().unwrap().get("account").is_none(), "모두 확인은 분류를 바꾸지 않는다");
    // 두 번 누르면 둘째도 첫째의 답(「그사이 거래가 바뀌었다」가 아니라). 다시 보내지 않는다
    let n = sent(&calls, "/ledger/reclass").len();
    assert_eq!(location(&post(s.served, "/ledger/review/confirm", its)), "/ledger/review?did=ledger_confirmed&n=3");
    assert_eq!(sent(&calls, "/ledger/reclass").len(), n);
    assert_eq!(location(&post(s.served, "/ledger/review/unverified", &format!("it={MART}-2"))), "/ledger/review?did=ledger_unverified");
    assert_eq!(sent(&calls, "/ledger/reclass").pop().unwrap()["unverified"], true);
    assert!(get(s.served, "/ledger/review?did=ledger_confirmed&n=3").text().contains("3건"));

    // 규칙 삭제
    assert_eq!(
        location(&post(s.served, "/ledger/rules/drop", &format!("pattern={}&side=out", enc("구독")))),
        "/ledger/review?did=ledger_rule_dropped"
    );
    let b = sent(&calls, "/ledger/rule").pop().unwrap();
    assert_eq!((b["pattern"].as_str(), b["archived"].as_bool()), (Some("구독"), Some(true)));
    assert_eq!(location(&post(s.served, "/ledger/rules/drop", "pattern=x&side=up")), "/ledger/review?say=bad_form");

    // .json 은 결과와 알림 글
    let mut h = served_form();
    h.retain(|(k, _)| *k != "Accept");
    h.push(("Accept", "application/json"));
    let r = request(s.served, "POST", "/ledger/review/confirm", Some(its.as_bytes()), &h);
    assert_eq!((r.status, r.json()["did"].as_str()), (200, Some("ledger_confirmed")), "{}", r.text());
}

#[test]
fn txn_page_shows_lines_and_the_fix_forms() {
    let (api, _, _) = ledger_api();
    let s = site(&api.url(), "");
    let v = get_json(s.served, "/ledger/txn/7001.json");
    assert_eq!(v["page"], "txn");
    let t = &v["txn"];
    assert_eq!((t["id"].as_str(), t["title"].as_str(), t["state"].as_str()), (Some("7001"), Some("원두 상회"), Some("posted")));
    let sum: Vec<&str> = t["sum"].as_array().unwrap().iter().map(|p| p["value"].as_str().unwrap()).collect();
    // 상태와 검토는 당연한 값(확정, 확인함)이면 쓰지 않는다. 거래처는 제목과 같으면 다시 쓰지 않는다
    assert_eq!(sum, ["-84,000", "2026-11-03 14:05"]);
    let facts: Vec<&str> = t["facts"].as_array().unwrap().iter().map(|p| p["value"].as_str().unwrap()).collect();
    assert_eq!(facts, ["원두 두 봉"]);
    // 줄: 계정 이름(코드는 칸으로만), 개인/사업 이름
    let lines = t["lines"].as_array().unwrap();
    assert_eq!(
        (lines[1]["name"].as_str(), lines[1]["entity"].as_str(), lines[1]["amount"].as_i64()),
        (Some("카페 재료"), Some("가게"), Some(84_000))
    );
    // 확인한 거래: 검토 필요로 표시(거래로 돌아옴), 고치기(줄은 차변/대변과 양수 금액, 끝에 빈 줄 둘), 취소, 영수증 올리기
    assert_eq!(names(&t["actions"]), ["ledger_review"]);
    assert_eq!(
        (t["actions"][0]["fields"]["review"].as_str(), t["actions"][0]["fields"]["back"].as_str()),
        (Some("needs_review"), Some("txn"))
    );
    let e = &t["edit"];
    assert_eq!((e["action"]["path"].as_str(), e["action"]["fields"]["v"].as_str()), (Some("/ledger/txn/7001/redo"), Some("1")));
    assert_eq!(e["lines"].as_array().unwrap().len(), 4);
    assert_eq!(e["lines"][0], serde_json::json!({"n": "1", "account": "LIA.CARD.A", "side": "credit", "amount": "84000", "entity": ""}));
    assert_eq!(e["lines"][1]["side"], "debit");
    assert_eq!(e["lines"][2]["n"], "");
    let accts: Vec<&str> = e["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["options"].as_array().unwrap())
        .map(|o| o["value"].as_str().unwrap())
        .collect();
    assert!(
        accts.contains(&"LIA.CARD.A")
            && accts.contains(&"LIA.VAT")
            && !accts.contains(&"EXP.OLD.MIGRATE.HOLD")
            && !accts.contains(&"EXP.GONE")
    );
    assert_eq!(t["void"]["path"], "/ledger/txn/7001/void");
    assert_eq!(t["upload"]["path"], "/ledger/txn/7001/receipts");
    assert!(t["receipts"].as_array().unwrap().is_empty());

    // HTML: 접은 고치기와 취소, 파일 올리기 양식(multipart), 사진과 PDF 만
    let html = get(s.served, "/ledger/txn/7001").text();
    assert!(html.contains("data-role=\"ledger-txn\" data-id=\"7001\" data-state=\"posted\" data-review=\"confirmed\""), "{html}");
    for sec in ["ledger-lines", "ledger-edit", "ledger-void", "ledger-receipts"] {
        assert!(html.contains(&format!("data-section=\"{sec}\"")), "{sec}");
    }
    assert!(html.contains("enctype=\"multipart/form-data\""));
    assert!(html.contains("type=\"file\" name=\"file\" accept=\"image/*,application/pdf\" required"), "{html}");
    assert!(html.contains("<select name=\"l0.account\" required"), "원래 줄은 계정을 꼭 고른다 {html}");
    assert!(html.contains("<select name=\"l2.account\">"), "더하는 빈 줄은 비워 둘 수 있다");
    assert!(html.contains("inputmode=\"numeric\""));
    assert!(!html.contains(">LIA.CARD.A<"), "계정 코드를 글로 보이지 않는다");

    // 영수증이 있는 거래: 파일 링크와 빼기. 마감 화면의 줄은 이 화면으로 온다
    let t = &get_json(s.served, "/ledger/txn/7003.json")["txn"];
    assert_eq!(
        (t["receipts"][0]["href"].as_str(), t["receipts"][0]["action"]["path"].as_str()),
        (Some("/file/900"), Some("/ledger/txn/7003/receipts/900/drop"))
    );
    // 임시 저장: 확정과 삭제, 고치기·취소 없음
    let t = &get_json(s.served, &format!("/ledger/txn/{DRAFT}.json"))["txn"];
    assert_eq!(names(&t["actions"]), ["ledger_post", "ledger_discard"]);
    assert_eq!(t["actions"][0]["fields"]["back"], "txn");
    assert!(t["edit"].is_null() && t["void"].is_null());
    assert_eq!(t["sum"].as_array().unwrap().len(), 3, "임시 저장은 검토 칸이 없다");
    // 검토 필요(시트에서 가져옴): 확인과 확인 못 함
    let t = &get_json(s.served, &format!("/ledger/txn/{MART}.json"))["txn"];
    assert_eq!(names(&t["actions"]), ["ledger_review", "ledger_review"]);
    assert_eq!(t["actions"][1]["fields"]["review"], "unverified");
    // 취소한 거래: 사유, 동작과 영수증 올리기 없음
    let t = &get_json(s.served, &format!("/ledger/txn/{VOIDED}.json"))["txn"];
    assert!(t["facts"].as_array().unwrap().iter().any(|p| p["value"] == "두 번 넣음"));
    assert!(t["actions"].as_array().unwrap().is_empty() && t["edit"].is_null() && t["upload"].is_null());
    // 고쳐서 만든 거래: 원래 거래로 가는 링크
    let t = &get_json(s.served, &format!("/ledger/txn/{REDONE}.json"))["txn"];
    assert_eq!(t["adjusts"], serde_json::json!({"txn": "7001", "href": "/ledger/txn/7001"}));
    // 없는 거래와 번호가 아닌 주소
    assert_eq!(get(s.served, "/ledger/txn/9999").status, 404);
    assert_eq!(get(s.served, "/ledger/txn/abc").status, 404);
    assert_eq!(get(s.served, "/ledger/txn/0123").status, 404);
    // .md
    let md = get(s.served, "/ledger/txn/7001.md").text();
    assert!(md.contains("원두 상회") && md.contains("POST /ledger/txn/7001/void"), "{md}");
}

fn multipart(boundary: &str, name: &str, mime: &str, data: &[u8]) -> Vec<u8> {
    let mut b =
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n")
            .into_bytes();
    b.extend_from_slice(data);
    b.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    b
}

#[test]
fn txn_writes_reach_the_api() {
    let (api, _, calls) = ledger_api();
    let s = site(&api.url(), "");
    let lines = "l0.n=1&l0.account=LIA.CARD.A&l0.side=credit&l0.amount=84000&l0.entity=\
                 &l1.n=2&l1.account=EXP.CAFE&l1.side=debit&l1.amount=80000&l1.entity=cafe\
                 &l2.n=&l2.account=EXP.FOOD&l2.side=debit&l2.amount=4%2C000&l2.entity=home\
                 &l3.n=&l3.account=&l3.side=debit&l3.amount=&l3.entity=";
    // 고쳐서 저장: 원래 거래를 취소하고 새 거래로(새 거래 화면으로 간다). 금액은 쉼표를 받고 차변은 +, 대변은 -
    let form = format!("v=1&date=2026-11-03&counterparty={}&memo={}&reason=&{lines}", enc("원두 상회"), enc("원두 두 봉"));
    let r = post(s.served, "/ledger/txn/7001/redo", &form);
    assert_eq!(location(&r), format!("/ledger/txn/{REDONE}?did=ledger_redone"));
    let b = sent(&calls, "/ledger/redo").pop().unwrap();
    assert_eq!(
        (b["id"].as_i64(), b["expected_version"].as_i64(), b["reason"].as_str(), b["date"].as_str()),
        (Some(7001), Some(1), Some("검토에서 고침"), Some("2026-11-03"))
    );
    assert_eq!(
        b["lines"],
        serde_json::json!([
            {"account": "LIA.CARD.A", "amount": -84000},
            {"account": "EXP.CAFE", "amount": 80000, "entity": "cafe"},
            {"account": "EXP.FOOD", "amount": 4000, "entity": "home"}
        ])
    );
    assert!(b.get("counterparty_item").is_none(), "거래처 글이 그대로면 거래처 항목 연결도 그대로");
    let html = get(s.served, &format!("/ledger/txn/{REDONE}?did=ledger_redone")).text();
    assert!(html.contains("data-role=\"toast\" data-code=\"ledger_redone\""), "{html}");
    // 거래처를 바꾸면 옛 거래처 항목 연결을 끊는다
    let r = post(s.served, "/ledger/txn/7001/redo", &format!("v=1&date=2026-11-03&counterparty={}&memo=&{lines}", enc("원두 도매")));
    assert_eq!(r.status, 303);
    assert_eq!(sent(&calls, "/ledger/redo").pop().unwrap()["counterparty_item"], Value::Null);
    // 합이 맞지 않으면 API 를 부르지 않고 친 값 그대로 양식을 다시 그린다(알림과 함께, 고치기 칸은 펼침)
    let n = sent(&calls, "/ledger/redo").len();
    let bad = lines.replace("l1.amount=80000", "l1.amount=81000");
    let r = post(s.served, "/ledger/txn/7001/redo", &format!("v=1&date=2026-11-03&counterparty=&memo={}&{bad}", enc("새 메모")));
    assert_eq!(r.status, 400, "{}", r.text());
    let html = r.text();
    assert!(html.contains("data-role=\"toast\" data-code=\"ledger_unbalanced\""), "{html}");
    assert!(html.contains("value=\"81000\"") && html.contains("value=\"새 메모\""), "친 값이 남는다 {html}");
    assert!(html.contains("data-role=\"bunch\" data-code=\"edit\" open"), "{html}");
    assert_eq!(sent(&calls, "/ledger/redo").len(), n);
    // 계정 없는 줄, 이관 보류, 줄 하나, 날짜, 금액
    let one = |form: &str| post(s.served, "/ledger/txn/7001/redo", form).status;
    assert_eq!(one(&format!("v=1&date=2026-11-03&{}", lines.replace("l2.account=EXP.FOOD", "l2.account="))), 400);
    assert_eq!(one(&format!("v=1&date=2026-11-03&{}", lines.replace("EXP.FOOD", "EXP.OLD.MIGRATE.HOLD"))), 400);
    assert_eq!(one("v=1&date=2026-11-03&l0.account=EXP.CAFE&l0.side=debit&l0.amount=1"), 400);
    assert_eq!(one(&format!("v=1&date=2026-13-03&{lines}")), 400);
    assert_eq!(one(&format!("v=1&date=2026-11-03&{}", lines.replace("l2.amount=4%2C000", "l2.amount=-4000"))), 400);
    assert_eq!(sent(&calls, "/ledger/redo").len(), n);
    // API 거절(판이 다름)도 양식을 다시 그린다
    let r = post(s.served, "/ledger/txn/7001/redo", &format!("v=5&date=2026-11-03&{lines}"));
    assert_eq!(r.status, 409);
    assert!(r.text().contains("data-code=\"ledger_version_changed\""));
    // .json 은 새 거래 주소
    let mut h = served_form();
    h.retain(|(k, _)| *k != "Accept");
    h.push(("Accept", "application/json"));
    let r = request(s.served, "POST", "/ledger/txn/7001/redo", Some(form.as_bytes()), &h);
    assert_eq!((r.status, r.json()["goto"].as_str()), (200, Some(&format!("/ledger/txn/{REDONE}")[..])), "{}", r.text());

    // 거래 취소: 사유가 꼭 있다
    assert_eq!(location(&post(s.served, "/ledger/txn/7001/void", "v=1&reason=")), "/ledger/txn/7001?say=ledger_need_void_reason");
    assert_eq!(
        location(&post(s.served, "/ledger/txn/7001/void", &format!("v=1&reason={}", enc("두 번 넣음")))),
        "/ledger/txn/7001?did=ledger_voided"
    );
    assert_eq!(sent(&calls, "/ledger/void").pop().unwrap()["reason"], "두 번 넣음");
    assert_eq!(
        location(&post(s.served, &format!("/ledger/txn/{DRAFT}/void"), "v=1&reason=x")),
        format!("/ledger/txn/{DRAFT}?say=ledger_not_posted")
    );

    // 영수증 붙이기(multipart): 파일 이름, 형식, 16진 글자
    let mut mh: Vec<(&str, &str)> = served_headers();
    mh.push(("Origin", "https://mac.example:8769"));
    mh.push(("Content-Type", "multipart/form-data; boundary=----testb0undary"));
    mh.push(("Accept", "text/html"));
    let body = multipart("----testb0undary", "영수증 12월.jpg", "image/jpeg", &[0xff, 0xd8, 0x01, 0xab]);
    let r = request(s.served, "POST", "/ledger/txn/7001/receipts", Some(&body), &mh);
    assert_eq!(location(&r), "/ledger/txn/7001?did=ledger_receipt");
    let b = sent(&calls, "/ledger/receipt").pop().unwrap();
    assert_eq!(
        (b["txn_id"].as_i64(), b["name"].as_str(), b["mime"].as_str(), b["hex"].as_str(), b["actor"].as_str()),
        (Some(7001), Some("영수증 12월.jpg"), Some("image/jpeg"), Some("ffd801ab"), Some("user"))
    );
    // 경로가 붙은 이름은 끝만, 사진이나 PDF 가 아니면 거절, 빈 파일도 거절
    let body = multipart("----testb0undary", "C:\\fakepath\\scan.pdf", "application/pdf", b"%PDF-1.4");
    assert_eq!(location(&request(s.served, "POST", "/ledger/txn/7001/receipts", Some(&body), &mh)), "/ledger/txn/7001?did=ledger_receipt");
    assert_eq!(sent(&calls, "/ledger/receipt").pop().unwrap()["name"], "scan.pdf");
    let n = sent(&calls, "/ledger/receipt").len();
    let body = multipart("----testb0undary", "a.txt", "text/plain", b"hello");
    assert_eq!(location(&request(s.served, "POST", "/ledger/txn/7001/receipts", Some(&body), &mh)), "/ledger/txn/7001?say=ledger_bad_file");
    let body = multipart("----testb0undary", "a.jpg", "image/jpeg", b"");
    assert_eq!(
        location(&request(s.served, "POST", "/ledger/txn/7001/receipts", Some(&body), &mh)),
        "/ledger/txn/7001?say=ledger_need_file"
    );
    assert_eq!(sent(&calls, "/ledger/receipt").len(), n);
    // 취소한 거래에는 API 가 거절
    let body = multipart("----testb0undary", "a.jpg", "image/jpeg", b"x");
    let r = request(s.served, "POST", &format!("/ledger/txn/{VOIDED}/receipts"), Some(&body), &mh);
    assert_eq!(location(&r), format!("/ledger/txn/{VOIDED}?say=ledger_txn_closed"));
    // 다른 곳에서 온 양식은 거절(같은 출처만)
    let mut other = mh.clone();
    other.retain(|(k, _)| *k != "Origin");
    other.push(("Origin", "https://evil.example"));
    let body = multipart("----testb0undary", "a.jpg", "image/jpeg", b"x");
    assert_eq!(request(s.served, "POST", "/ledger/txn/7001/receipts", Some(&body), &other).status, 403);
    // 영수증 빼기
    assert_eq!(location(&post(s.served, "/ledger/txn/7003/receipts/900/drop", "")), "/ledger/txn/7003?did=ledger_receipt_dropped");
    let b = sent(&calls, "/ledger/receipt/drop").pop().unwrap();
    assert_eq!((b["txn_id"].as_i64(), b["file_id"].as_i64()), (Some(7003), Some(900)));
}

#[test]
fn balances_show_checks_and_fix_forms() {
    let (api, _, calls) = ledger_api();
    let s = site(&api.url(), "");
    let v = get_json(s.served, "/ledger/balances.json");
    assert_eq!(v["page"], "balances");
    let b = &v["balances"];
    let sum: Vec<String> =
        b["sum"].as_array().unwrap().iter().map(|p| format!("{} {}", p["label"].as_str().unwrap(), p["value"].as_str().unwrap())).collect();
    // 통장, 카드 수는 목록이 보여서 세지 않고 차이 있음과 대조 안 함만
    assert_eq!(sum, ["차이 있음 1건", "대조 안 함 1건"]);
    let cards = b["accounts"].as_array().unwrap();
    let by = |code: &str| cards.iter().find(|c| c["code"] == code).unwrap();
    // 가게 통장: 확인한 적 없고 마이너스(경고, 펼침)
    let biz = by("AST.BANK.BIZ");
    assert_eq!((biz["checked"].is_null(), biz["warn"].as_bool(), biz["off"].as_bool()), (true, Some(true), Some(false)));
    // 생활 통장: 확인한 잔액과 차이
    let main = by("AST.BANK.MAIN");
    assert_eq!(main["off"], true);
    assert!(main["checked"].as_str().unwrap().contains("2026-11-30") && main["checked"].as_str().unwrap().contains("+2,000"), "{main}");
    assert_eq!(
        (main["action"]["path"].as_str(), main["action"]["fields"]["account"].as_str()),
        (Some("/ledger/balances/fix"), Some("AST.BANK.MAIN"))
    );
    // 카드: 맞음
    let card = by("LIA.CARD.A");
    assert_eq!((card["off"].as_bool(), card["type"].as_str()), (Some(false), Some("liability")));
    assert!(card["checked"].as_str().unwrap().contains("일치"));

    let html = get(s.served, "/ledger/balances").text();
    assert!(html.contains("data-role=\"ledger-balance\" data-code=\"AST.BANK.MAIN\" data-off=\"true\""), "{html}");
    assert!(html.contains("data-role=\"bunch\" data-code=\"AST.BANK.MAIN\" open"), "안 맞는 계정은 펼친다 {html}");
    assert!(!html.contains("data-role=\"bunch\" data-code=\"LIA.CARD.A\" open"));
    assert!(html.contains("name=\"as_of\" value=\"2026-"), "날짜 칸은 오늘");
    assert!(html.contains("갚을 금액"), "카드는 갚을 금액");

    // 잔액 맞추기: 차이가 있으면 맞추는 거래, 같으면 그대로
    assert_eq!(
        location(&post(s.served, "/ledger/balances/fix", "account=AST.BANK.MAIN&as_of=2026-11-30&balance=1%2C250%2C000")),
        "/ledger/balances?did=ledger_opened"
    );
    let sent_b = sent(&calls, "/ledger/opening").pop().unwrap();
    assert_eq!(
        (sent_b["account"].as_str(), sent_b["as_of"].as_str(), sent_b["balance"].as_i64(), sent_b["actor"].as_str()),
        (Some("AST.BANK.MAIN"), Some("2026-11-30"), Some(1_250_000), Some("user"))
    );
    // 두 번 누르면 둘째도 첫째의 답(맞춘 뒤라 「장부 잔액과 같습니다」로 대조 기록을 하나 더 남기지 않는다)
    let n = sent(&calls, "/ledger/opening").len();
    assert_eq!(
        location(&post(s.served, "/ledger/balances/fix", "account=AST.BANK.MAIN&as_of=2026-11-30&balance=1%2C250%2C000")),
        "/ledger/balances?did=ledger_opened"
    );
    assert_eq!(sent(&calls, "/ledger/opening").len(), n);
    assert_eq!(
        location(&post(s.served, "/ledger/balances/fix", &format!("account=AST.BANK.MAIN&as_of=2026-12-28&balance={MAIN_NOW}"))),
        "/ledger/balances?did=ledger_balance_same"
    );
    // 마이너스 잔액도 받는다(마이너스 통장)
    assert_eq!(
        location(&post(s.served, "/ledger/balances/fix", "account=AST.BANK.BIZ&as_of=2026-12-28&balance=-20000")),
        "/ledger/balances?did=ledger_opened"
    );
    assert_eq!(sent(&calls, "/ledger/opening").pop().unwrap()["balance"], -20000);
    // 칸이 틀리면 API 를 부르지 않는다
    let n = sent(&calls, "/ledger/opening").len();
    assert_eq!(
        location(&post(s.served, "/ledger/balances/fix", "account=AST.BANK.MAIN&as_of=2026-11-31&balance=1")),
        "/ledger/balances?say=ledger_bad_date"
    );
    assert_eq!(
        location(&post(s.served, "/ledger/balances/fix", "account=AST.BANK.MAIN&as_of=2026-11-30&balance=")),
        "/ledger/balances?say=ledger_need_balance"
    );
    assert_eq!(
        location(&post(s.served, "/ledger/balances/fix", "account=&as_of=2026-11-30&balance=1")),
        "/ledger/balances?say=ledger_need_account"
    );
    assert_eq!(sent(&calls, "/ledger/opening").len(), n);
    assert!(get(s.served, "/ledger/balances?say=ledger_bad_date").text().contains("data-role=\"toast\""));
}

/// UI 규칙(12/28): 뻔한 설명과 요약 수, 당연한 상태의 배지는 그리지 않고, 다른 화면으로 가는 줄은 줄 전체가 링크다.
#[test]
fn ledger_screens_draw_only_what_is_needed() {
    let (api, _, _) = ledger_api();
    let s = site(&api.url(), "");
    // 마감: 요약 수와 「이상 없음」은 없고, 배지는 막는 것(임시 저장, 영수증, 잔액)에만. 알아 둘 것은 수만 글로
    let html = get(s.served, &format!("/ledger/close?month={BLOCKED}")).text();
    assert!(!html.contains("data-role=\"sum\""), "{html}");
    assert!(!html.contains("data-role=\"ledger-integrity\""), "회계 검사는 어긋났을 때만");
    assert_eq!(html.matches("<span class=\"st\">").count(), 3, "{html}");
    assert!(html.contains("<span class=\"n\">"), "알아 둘 것의 수");
    assert!(html.contains("<a class=\"lrow\" href=\"/ledger/txn/7001\">"), "영수증 없는 거래는 줄 전체가 링크 {html}");
    assert!(!html.contains("넷 다 없음이어야") && !html.contains("달을 누르면"), "뻔한 풀이 글");
    // 검토: 요약 수와 갈래 풀이는 없고(가져오기 보류는 할 일을 알려서 남긴다), 펼치는 줄은 화살표가 있다
    let html = get(s.served, "/ledger/review").text();
    assert!(!html.contains("data-role=\"sum\""), "{html}");
    assert!(html.contains("시트에서 가져올 때"), "가져오기 보류 풀이");
    assert!(!html.contains("확정해야 장부와") && !html.contains("위에서부터 차례로"), "뻔한 풀이 글");
    let rows = html.matches("data-role=\"fold-row\"").count();
    assert!(rows > 0 && html.matches("#i-chev").count() >= rows, "줄마다 화살표");
    // 거래: 제목 옆 번호, 날짜 꼴 풀이, 비운 영수증 글은 없고, 영수증이 고치기와 취소보다 먼저(취소가 맨 끝)
    let html = get(s.served, "/ledger/txn/7001").text();
    assert!(!html.contains("거래 7001") && !html.contains("2026-12-28 꼴") && !html.contains("붙인 영수증이 없습니다"), "{html}");
    let at = |sec: &str| html.find(&format!("data-section=\"{sec}\"")).unwrap();
    assert!(
        at("ledger-lines") < at("ledger-receipts") && at("ledger-receipts") < at("ledger-edit") && at("ledger-edit") < at("ledger-void")
    );
    let html = get(s.served, "/ledger/txn/7003").text();
    assert!(html.contains("<a class=\"lrow\" href=\"/file/900\">"), "영수증 줄 전체가 링크 {html}");
    // 잔액: 칩과 같은 제목, 칸 풀이는 없다
    let html = get(s.served, "/ledger/balances").text();
    assert!(!html.contains(">잔액</h2>") && !html.contains("원 단위 숫자"), "{html}");
    // 받은 내역: 요약은 「n건 확정」이 넣을 것(수와 합계)만
    let v = get_json(s.served, "/ledger/inbox.json");
    let sum: Vec<&str> = v["inbox"]["sum"].as_array().unwrap().iter().map(|p| p["label"].as_str().unwrap()).collect();
    assert_eq!(sum, ["자동 분류", "자동 분류 합계"]);
    let html = get(s.served, "/ledger/inbox").text();
    assert!(!html.contains("줄을 누르면 그 아래에서") && !html.contains("분류를 고르고 확정해 주세요"), "{html}");
}

// --- 셋째 묶음: 내역(`/ledger/txns`)과 내역 추가, 통계(`/ledger/report`), 찾기(`/ledger/find`) ---

fn labels(sum: &Value) -> Vec<(&str, &str)> {
    sum.as_array().unwrap().iter().map(|p| (p["label"].as_str().unwrap(), p["value"].as_str().unwrap())).collect()
}

fn row_ids(rows: &Value) -> Vec<&str> {
    rows.as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect()
}

fn opts(groups: &Value) -> Vec<(&str, Vec<&str>)> {
    groups
        .as_array()
        .unwrap()
        .iter()
        .map(|g| (g["label"].as_str().unwrap(), g["options"].as_array().unwrap().iter().map(|o| o["value"].as_str().unwrap()).collect()))
        .collect()
}

fn json_post(port: u16, path: &str, body: &str) -> Resp {
    let mut h = served_form();
    h.retain(|(k, _)| *k != "Accept");
    h.push(("Accept", "application/json"));
    request(port, "POST", path, Some(body.as_bytes()), &h)
}

#[test]
fn txns_list_the_month_by_day() {
    let (api, seen, _) = ledger_api();
    let s = site(&api.url(), "");
    // 기본은 이번 달. 요약은 확정한 것만(임시 저장과 취소는 빠진다)이고 이번 달은 지난달 같은 날까지와 견준다
    let v = get_json(s.served, "/ledger/txns.json");
    assert_eq!(v["page"], "txns");
    let m = &v["txns"];
    assert_eq!((m["month"].as_str(), m["label"].as_str()), (Some("2026-12"), Some("2026년 12월")));
    assert_eq!(labels(&m["sum"]), [("수입", "350,000"), ("지출", "177,400"), ("차액", "+172,600")]);
    assert_eq!(m["versus"], "11월 이맘때보다 수입 70,000 많음 | 지출 32,600 적음 | 차액 102,600 많음");
    assert_eq!(
        (m["prev"]["href"].as_str(), m["next"]["href"].as_str()),
        (Some("/ledger/txns?month=2026-11"), Some("/ledger/txns?month=2027-01"))
    );
    {
        let seen = seen.lock().unwrap();
        for p in [
            "/ledger/txns?month=2026-12&limit=1000",
            "/ledger/pnl?from=2026-12&to=2026-12",
            "/ledger/pnl/by?by=project&from=2026-11-01&to=2026-11-28",
        ] {
            assert!(seen.iter().any(|(x, _)| x == p), "{p} {seen:?}");
        }
    }
    // 하루씩(새 날부터). 그날 합계는 확정한 돈만(이체, 임시 저장, 취소는 뺀다)
    let days = m["days"].as_array().unwrap();
    let dates: Vec<&str> = days.iter().map(|d| d["date"].as_str().unwrap()).collect();
    assert_eq!(dates, ["2026-12-28", "2026-12-27", "2026-12-26", "2026-12-20", "2026-12-05", "2026-12-02"]);
    let totals: Vec<i64> = days.iter().map(|d| d["total"].as_i64().unwrap()).collect();
    assert_eq!(totals, [326_500, -84_000, 0, -9_900, -60_000, 0]);
    assert_eq!(days[0]["label"], "12월 28일 월");
    let row = |day: usize, i: usize| &days[day]["rows"][i];
    assert_eq!(row_ids(&days[0]["rows"]), ["7802", "7801"]);
    let (sales, mart) = (row(0, 0), row(0, 1));
    assert_eq!((sales["title"].as_str(), sales["amount"].as_i64()), (Some("매출 입금"), Some(350_000)));
    assert_eq!(sales["meta"], serde_json::json!(["매출", "가게 통장"]));
    assert_eq!((mart["amount"].as_i64(), mart["href"].as_str()), (Some(-23_500), Some("/ledger/txn/7801")));
    // 거래처가 없으면 메모, 이체는 「이체」와 어디서 어디로, 예외 상태만 배지
    let draft = row(2, 0);
    assert_eq!((draft["title"].as_str(), draft["flags"].clone()), (Some("현금 영수증"), serde_json::json!(["임시 저장"])));
    let (subs, moved) = (row(3, 0), row(3, 1));
    assert_eq!(subs["flags"], serde_json::json!(["검토 필요"]));
    assert_eq!((moved["title"].as_str(), moved["transfer"].as_bool(), moved["amount"].as_i64()), (Some("이체"), Some(true), Some(300_000)));
    assert_eq!(moved["meta"], serde_json::json!(["생활 통장에서 예시 카드로"]));
    assert_eq!(row(4, 0)["meta"], serde_json::json!(["카페 재료", "식비", "예시 카드"]));
    assert_eq!((row(5, 0)["void"].as_bool(), row(5, 0)["flags"].clone()), (Some(true), serde_json::json!(["취소"])));
    assert!(
        days.iter()
            .flat_map(|d| d["rows"].as_array().unwrap())
            .filter(|r| r["id"] != "7804" && r["id"] != "7806" && r["id"] != "7401")
            .all(|r| r["flags"] == serde_json::json!([])),
        "정상 거래에는 배지가 없다"
    );

    // 내역 추가: 통장/카드, 분류(지출, 수입, 이체), 개인/사업(보관한 것은 빼고 첫째가 기본), 오늘, 부가세 계정이 있어 세액 칸
    let a = &m["add"];
    assert_eq!(
        (a["action"]["path"].as_str(), a["date"].as_str(), a["entity"].as_str()),
        (Some("/ledger/txns/add"), Some("2026-12-28"), Some("home"))
    );
    assert_eq!(a["vat"], true);
    assert_eq!(
        opts(&a["categories"]),
        [
            ("지출", vec!["EXP.FOOD", "EXP.CAFE", "EXP.SUBS"]),
            ("수입", vec!["INC.SALES"]),
            ("이체(받는 통장/카드)", vec!["AST.BANK.MAIN", "AST.BANK.BIZ", "LIA.CARD.A", "EQ.OPEN"])
        ]
    );
    let money: Vec<&str> = opts(&a["money_accounts"]).into_iter().flat_map(|g| g.1).collect();
    assert_eq!(money, ["AST.BANK.MAIN", "AST.BANK.BIZ", "LIA.CARD.A"]);
    let ents: Vec<&str> = a["entities"].as_array().unwrap().iter().map(|e| e["value"].as_str().unwrap()).collect();
    assert_eq!(ents, ["home", "cafe"]);
    // 화면 칩 일곱(지금 화면은 내역), 옛 화면 링크는 계정만
    let nav: Vec<&str> = v["nav"].as_array().unwrap().iter().map(|c| c["href"].as_str().unwrap()).collect();
    assert_eq!(
        nav,
        ["/ledger/inbox", "/ledger/review", "/ledger/balances", "/ledger/close", "/ledger/txns", "/ledger/report", "/ledger/find"]
    );
    let old: Vec<&str> = v["old"].as_array().unwrap().iter().map(|o| o["href"].as_str().unwrap()).collect();
    assert_eq!(old, ["https://old.example:8769/ledger/accounts"]);

    // HTML: 줄 전체가 그 거래 링크, 달 넘기기, 추가 칸은 접혀 있고 금액은 숫자 자판
    let html = get(s.served, "/ledger/txns").text();
    assert!(
        html.contains("data-role=\"ledger\" data-code=\"txns\" data-keep-query=\"month year entity q from to account min max state\""),
        "{html}"
    );
    assert!(
        html.contains("<a class=\"lrow mrow\" href=\"/ledger/txn/7805\" data-role=\"ledger-row\" data-id=\"7805\" data-transfer=\"1\">"),
        "{html}"
    );
    assert!(html.contains("data-id=\"7401\" data-void=\"1\""));
    assert_eq!(html.matches("data-role=\"ledger-row\"").count(), 8);
    assert!(
        html.contains("href=\"/ledger/txns?month=2026-11\" rel=\"prev\"")
            && html.contains("href=\"/ledger/txns?month=2027-01\" rel=\"next\"")
    );
    assert!(html.contains("data-role=\"bunch\" data-code=\"add\">"), "추가 칸은 접힘 {html}");
    assert!(html.contains("action=\"/ledger/txns/add\"") && html.contains("name=\"amount\"") && html.contains("inputmode=\"numeric\""));
    assert!(html.contains("name=\"vat10\""));
    assert!(!html.contains(">EXP.") && !html.contains(">LIA."), "계정 코드를 글로 보이지 않는다");
    assert!(
        !html.contains("href=\"https://old.example:8769/ledger/find\"")
            && html.contains("href=\"https://old.example:8769/ledger/accounts\"")
    );
    let md = get(s.served, "/ledger/txns.md").text();
    assert!(md.contains("매출 입금") && md.contains("POST /ledger/txns/add") && md.contains("/ledger/txns.md?month=2026-11"), "{md}");

    // 지난 달: 지난달 전체와 견준다. 거래처도 메모도 없으면 분류 이름
    let v = get_json(s.served, "/ledger/txns.json?month=2026-11");
    let m = &v["txns"];
    assert_eq!(labels(&m["sum"]), [("수입", "0"), ("지출", "162,500"), ("차액", "-162,500")]);
    assert_eq!(m["versus"], "10월보다 수입 같음 | 지출 152,500 많음 | 차액 152,500 적음");
    assert!(seen.lock().unwrap().iter().any(|(p, _)| p == "/ledger/pnl?from=2026-10&to=2026-10"));
    let titles: Vec<&str> =
        m["days"].as_array().unwrap().iter().flat_map(|d| d["rows"].as_array().unwrap()).map(|r| r["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["원두 상회", "카페 재료", "포장재 상사", "동네 마트"]);
    let plain = &m["days"][1]["rows"][0];
    assert_eq!(plain["meta"], serde_json::json!(["예시 카드"]), "제목이 된 분류 이름은 둘째 줄에 다시 쓰지 않는다");
    // 빈 달: 요약도 견주기도 없이 한 줄. 이상한 달은 이번 달
    let v = get_json(s.served, "/ledger/txns.json?month=2027-01");
    assert_eq!(
        (v["txns"]["sum"].clone(), v["txns"]["versus"].clone(), v["txns"]["days"].clone()),
        (serde_json::json!([]), Value::Null, serde_json::json!([]))
    );
    assert!(get(s.served, "/ledger/txns?month=2027-01").text().contains("이 달 내역이 없습니다."));
    assert_eq!(get_json(s.served, "/ledger/txns.json?month=2026-13")["txns"]["month"], "2026-12");

    // 이 맥 안 문은 보기만(추가 칸 없음), 봇은 읽기도 쓰기도 403
    let html = request(s.local, "GET", "/ledger/txns", None, &[]).text();
    assert!(html.contains("data-role=\"ledger-row\"") && !html.contains("data-action=\"ledger_add\""), "{html}");
    let bot = format!("Bearer {BOT_TOKEN}");
    for path in ["/ledger/txns", "/ledger/report", "/ledger/find?q=x", "/ledger/txns.json"] {
        let r = request(s.local, "GET", path, None, &[("Authorization", &bot), ("Accept", "application/json")]);
        assert_eq!((r.status, r.json()["blocks"][0]["code"].as_str()), (403, Some("human_only")), "{path} {}", r.text());
    }
    let r = request(
        s.local,
        "POST",
        "/ledger/txns/add",
        Some(b"{\"amount\": \"1000\"}"),
        &[("Authorization", &bot), ("Accept", "application/json")],
    );
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{}", r.text());
}

#[test]
fn add_entry_saves_from_the_month_page() {
    let (api, _, calls) = ledger_api();
    let s = site(&api.url(), "");
    // 지출: 통장/카드에서 본 부호(나가면 -)로 임시 저장을 만들고 바로 확정한다. 그 달 내역으로 돌아가며 통장/카드와 개인/사업을 남긴다
    let form = format!(
        "amount=12%2C000&date=2026-12-27&account=LIA.CARD.A&category=EXP.FOOD&entity=home&counterparty={}&memo=&vat=",
        enc("분식집")
    );
    let r = post(s.served, "/ledger/txns/add", &form);
    assert_eq!(location(&r), "/ledger/txns?month=2026-12&acc=LIA.CARD.A&ent=home&did=ledger_added");
    assert_eq!(
        sent(&calls, "/ledger/draft").pop().unwrap(),
        serde_json::json!({"date": "2026-12-27", "account": "LIA.CARD.A", "category": "EXP.FOOD", "amount": -12000, "entity": "home",
                           "counterparty": "분식집", "actor": "user"})
    );
    assert_eq!(sent(&calls, "/ledger/post").pop().unwrap()["ids"], serde_json::json!([ADDED]));
    // 돌아온 화면: 알림, 추가 칸은 펼친 채 방금 쓴 통장/카드와 개인/사업을 골라 둔다
    let html = get(s.served, "/ledger/txns?month=2026-12&acc=LIA.CARD.A&ent=cafe&did=ledger_added").text();
    assert!(html.contains("data-role=\"toast\" data-code=\"ledger_added\""), "{html}");
    assert!(html.contains("data-role=\"bunch\" data-code=\"add\" open"), "{html}");
    assert!(
        html.contains("<option value=\"LIA.CARD.A\" selected>예시 카드</option>")
            && html.contains("<option value=\"cafe\" selected>가게</option>")
    );
    // 임시 저장만: 확정하지 않는다
    let n = sent(&calls, "/ledger/post").len();
    assert_eq!(
        location(&post(s.served, "/ledger/txns/add", &format!("{form}&draft=1"))),
        "/ledger/txns?month=2026-12&acc=LIA.CARD.A&ent=home&did=ledger_drafted"
    );
    assert_eq!(sent(&calls, "/ledger/post").len(), n);
    // 수입: 들어온 돈은 +, 세액을 11분의 1로
    let r = post(s.served, "/ledger/txns/add", "amount=110000&date=2026-12-28&account=AST.BANK.BIZ&category=INC.SALES&entity=cafe&vat10=1");
    assert_eq!(r.status, 303);
    let b = sent(&calls, "/ledger/draft").pop().unwrap();
    assert_eq!((b["amount"].as_i64(), b["vat"].as_i64(), b["category"].as_str()), (Some(110_000), Some(10_000), Some("INC.SALES")));
    // 이체: 받는 통장/카드를 분류 칸에서 고른다(나가는 쪽 부호), 세액은 넣지 않는다
    let r = post(s.served, "/ledger/txns/add", "amount=300000&date=2026-12-20&account=AST.BANK.MAIN&category=LIA.CARD.A&entity=&vat10=1");
    assert_eq!(r.status, 303);
    let b = sent(&calls, "/ledger/draft").pop().unwrap();
    assert_eq!((b["amount"].as_i64(), b.get("vat"), b.get("entity")), (Some(-300_000), None, None));

    // 받지 않으면 API 를 부르지 않고 친 값 그대로 다시 그린다(추가 칸은 펼침)
    let (n, posts) = (sent(&calls, "/ledger/draft").len(), sent(&calls, "/ledger/post").len());
    let again = |form: &str, code: &str, status: u16| {
        let r = post(s.served, "/ledger/txns/add", form);
        assert_eq!(r.status, status, "{form} {}", r.text());
        let html = r.text();
        assert!(html.contains(&format!("data-role=\"toast\" data-code=\"{code}\"")), "{form} {html}");
        assert!(html.contains("data-role=\"bunch\" data-code=\"add\" open"), "{form}");
        html
    };
    let html = again("amount=5000&date=2026-12-27&account=LIA.CARD.A&category=LIA.CARD.A&memo=x", "ledger_same_account", 400);
    assert!(html.contains("value=\"5000\"") && html.contains("value=\"x\""), "{html}");
    again("amount=5000&date=2026-12-27&account=EXP.FOOD&category=EXP.CAFE", "ledger_bad_kind", 400);
    again("amount=abc&date=2026-12-27&account=LIA.CARD.A&category=EXP.FOOD", "ledger_bad_amount", 400);
    again("amount=-5000&date=2026-12-27&account=LIA.CARD.A&category=EXP.FOOD", "ledger_bad_amount", 400);
    again("amount=5000&date=2026-12-32&account=LIA.CARD.A&category=EXP.FOOD", "ledger_bad_date", 400);
    again("amount=5000&date=2026-12-27&account=&category=EXP.FOOD", "ledger_need_account", 400);
    again("amount=5000&date=2026-12-27&account=LIA.CARD.A&category=", "ledger_need_category", 400);
    let html = again("amount=11000&date=2026-12-27&account=LIA.CARD.A&category=EXP.FOOD&vat=12000", "ledger_bad_vat", 400);
    assert!(html.contains("value=\"12000\""));
    assert_eq!(sent(&calls, "/ledger/draft").len(), n);
    // API 거절(보관한 분류, 매입 부가세 계정 없음)도 다시 그린다
    again("amount=5000&date=2026-12-27&account=LIA.CARD.A&category=EXP.GONE", "ledger_unknown_account", 400);
    again("amount=11000&date=2026-12-27&account=LIA.CARD.A&category=EXP.FOOD&vat=1000", "ledger_no_vat_account", 409);
    assert_eq!(sent(&calls, "/ledger/post").len(), posts, "거절된 것은 확정하지 않는다");
    // .json 은 새 거래 주소
    let r = json_post(s.served, "/ledger/txns/add", &form);
    assert_eq!((r.status, r.json()["goto"].as_str()), (200, Some(&format!("/ledger/txn/{ADDED}")[..])), "{}", r.text());
}

#[test]
fn report_shows_the_year() {
    let (api, seen, _) = ledger_api();
    let s = site(&api.url(), "");
    let v = get_json(s.served, "/ledger/report.json");
    assert_eq!(v["page"], "report");
    let r = &v["report"];
    let (i, x) = YEAR.iter().fold((0, 0), |a, m| (a.0 + m.0, a.1 + m.1));
    assert_eq!((r["year"].as_i64(), r["label"].as_str(), r["entity"].clone()), (Some(2026), Some("2026년"), Value::Null));
    assert_eq!(r["total"], serde_json::json!({"income": i, "expense": x, "net": i - x}));
    assert_eq!(labels(&r["sum"]), [("수입", "29,650,000"), ("지출", "24,307,400"), ("차액", "+5,342,600")]);
    assert_eq!(r["drafts"], 2);
    let months = r["months"].as_array().unwrap();
    assert_eq!(months.len(), 12);
    assert_eq!((months[0]["label"].as_str(), months[0]["href"].as_str()), (Some("1월"), Some("/ledger/txns?month=2026-01")));
    // 분류: 큰 것부터, 비중은 그 쪽 합에 견준 값. 0 인 분류는 뺀다
    let cats = |k: &str| -> Vec<(String, String)> {
        r[k].as_array().unwrap().iter().map(|c| (c["name"].as_str().unwrap().to_owned(), c["share"].as_str().unwrap().to_owned())).collect()
    };
    let pairs = |v: &[(&str, &str)]| -> Vec<(String, String)> { v.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect() };
    assert_eq!(
        cats("expense_categories"),
        pairs(&[("카페 재료", "50%"), ("임대료", "29%"), ("식비", "19%"), ("구독", "1% 미만"), ("옛 분류", "1% 미만")])
    );
    assert_eq!(cats("income_categories"), pairs(&[("매출", "99%"), ("기타 수입", "1% 미만")]));
    let projects: Vec<&str> = r["projects"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(projects, ["가게 새 단장", "지운 프로젝트", "프로젝트 없음"]);
    let vat: Vec<&str> = r["vat"].as_array().unwrap().iter().map(|p| p["label"].as_str().unwrap()).collect();
    assert_eq!(vat, ["1분기", "2분기", "3분기", "4분기", "1기(1~6월)", "2기(7~12월)"]);
    assert_eq!((r["vat"][0]["net"].as_i64(), r["vat_missing"].as_bool()), (Some(230_000), Some(false)));
    let ents: Vec<(&str, bool)> =
        r["entities"].as_array().unwrap().iter().map(|c| (c["label"].as_str().unwrap(), c["here"].as_bool().unwrap())).collect();
    assert_eq!(ents, [("전체", true), ("개인", false), ("가게", false), ("접은 가게", false)]);
    {
        let seen = seen.lock().unwrap();
        for p in ["/ledger/pnl?from=2026-01&to=2026-12", "/ledger/pnl/by?by=project&from=2026-01-01&to=2026-12-31", "/ledger/vat?year=2026"]
        {
            assert!(seen.iter().any(|(x, _)| x == p), "{p}");
        }
    }
    // 개인/사업으로 거르면 세 API 모두에 넘긴다. 해 넘기기에도 남는다
    let v = get_json(s.served, "/ledger/report.json?year=2026&entity=cafe");
    let r = &v["report"];
    assert_eq!((r["entity"].as_str(), r["prev"]["href"].as_str()), (Some("cafe"), Some("/ledger/report?year=2025&entity=cafe")));
    assert_eq!(r["total"]["income"].as_i64(), Some(YEAR.iter().map(|m| m.0 * 7 / 10).sum::<i64>()));
    {
        let seen = seen.lock().unwrap();
        for p in [
            "/ledger/pnl?from=2026-01&to=2026-12&entity=cafe",
            "/ledger/pnl/by?by=project&from=2026-01-01&to=2026-12-31&entity=cafe",
            "/ledger/vat?year=2026&entity=cafe",
        ] {
            assert!(seen.iter().any(|(x, _)| x == p), "{p}");
        }
    }
    // 이상한 해와 개인/사업 코드는 버린다. 매입 부가세 계정이 없던 해는 알린다
    let v = get_json(s.served, "/ledger/report.json?year=abcd&entity=Bad%20Code");
    assert_eq!((v["report"]["year"].as_i64(), v["report"]["entity"].clone()), (Some(2026), Value::Null));
    assert_eq!(get_json(s.served, "/ledger/report.json?year=2025")["report"]["vat_missing"], true);

    // HTML: 막대 그림(인라인 style 없이), 달 칸은 그 달 내역 링크, 반기 줄 표시, 칩 줄
    let html = get(s.served, "/ledger/report").text();
    assert!(html.contains("data-role=\"bars\"") && html.contains("role=\"img\""), "{html}");
    assert!(!html.contains("style=\""), "화면 정책이 인라인 style 을 막는다");
    assert_eq!(html.matches("<rect class=\"ba\"").count() + html.matches("<rect class=\"bb\"").count(), 24);
    assert!(!html.contains("class=\"k b\"") && !html.contains("class=\"b\""), "막대 그림 칸은 단추(.b) 모양을 받지 않는다");
    assert!(html.contains("<a class=\"tl\" href=\"/ledger/txns?month=2026-03\">"));
    assert!(html.contains("<tr class=\"half\">"));
    assert!(html.contains("data-role=\"ledger-entities\""));
    assert!(html.contains("임시 저장 2건은 빠져 있습니다."));
    let md = get(s.served, "/ledger/report.md").text();
    assert!(md.contains("카페 재료") && md.contains("1기(1~6월)"), "{md}");
}

#[test]
fn find_txns_by_words_dates_and_amounts() {
    let (api, seen, _) = ledger_api();
    let s = site(&api.url(), "");
    let found = |q: &str| get_json(s.served, &format!("/ledger/find.json?{q}"))["find"].clone();
    // 거름이 없으면 찾지 않는다(API 를 부르지 않는다)
    let f = found("");
    assert_eq!(f["found"], Value::Null);
    assert!(!seen.lock().unwrap().iter().any(|(p, _)| p.starts_with("/ledger/find")));
    // 계정 고르기: 종류별, 보관한 것은 이름 뒤에, 이관 보류는 뺀다. 상태 셋
    let accounts: Vec<&str> = opts(&f["accounts"]).into_iter().flat_map(|g| g.1).collect();
    assert!(accounts.contains(&"EXP.GONE") && !accounts.contains(&"EXP.OLD.MIGRATE.HOLD"), "{accounts:?}");
    assert!(f["accounts"].to_string().contains("옛 분류 (보관)"));
    assert_eq!(opts(&f["states"]), [("", vec!["posted", "draft", "void"])]);
    assert!(seen.lock().unwrap().iter().any(|(p, _)| p == "/ledger/accounts?archived=1"));

    // 말로 찾기: 달마다 묶고 들어온 돈, 나간 돈(확정한 것만)
    let f = found(&format!("q={}", enc("원두")));
    assert!(seen.lock().unwrap().iter().any(|(p, _)| p == "/ledger/find?limit=200&q=%EC%9B%90%EB%91%90"));
    let g = &f["found"];
    assert_eq!((g["count"].as_i64(), g["cut"].as_bool()), (Some(2), Some(false)));
    assert_eq!(labels(&g["sum"]), [("찾은 거래", "2건"), ("나간 돈", "-168,000")]);
    let months: Vec<(&str, Vec<&str>)> =
        g["months"].as_array().unwrap().iter().map(|m| (m["label"].as_str().unwrap(), row_ids(&m["rows"]))).collect();
    assert_eq!(months, [("2026년 12월", vec!["7803"]), ("2026년 11월", vec!["7001"])]);
    assert_eq!(g["months"][0]["rows"][0]["date"], "12.27");
    // 숫자만이면 그 금액도, 분류 이름도 찾는다
    let ids = |f: &Value| -> Vec<String> {
        f["found"]["months"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|m| row_ids(&m["rows"]).into_iter().map(str::to_owned).collect::<Vec<_>>())
            .collect()
    };
    assert_eq!(ids(&found("q=84%2C000")), ["7803", "7001"]);
    assert_eq!(ids(&found(&format!("q={}", enc("구독")))), ["7806"]);
    // 날짜, 상태, 계정과 금액
    assert_eq!(ids(&found("from=2026-12-20&to=2026-12-27")), ["7803", "7804", "7806", "7805"]);
    assert_eq!(ids(&found("state=void")), ["7401"]);
    // 금액은 줄 금액(부가세 줄 빼고) 가운데 하나가 그 사이면 된다(포장재 상사는 카드 줄 60,000)
    let f = found("account=EXP.CAFE&min=50000&max=90000");
    assert_eq!(
        (ids(&f), f["account"].as_str(), f["min"].as_str()),
        (vec!["7803".to_owned(), "7807".to_owned(), "7001".to_owned()], Some("EXP.CAFE"), Some("50000"))
    );
    // 이체와 수입이 든 결과: 들어온 돈만 세고 이체는 뺀다
    let f = found("from=2026-12-20&to=2026-12-28&state=posted");
    assert_eq!(labels(&f["found"]["sum"]), [("찾은 거래", "5건"), ("들어온 돈", "+350,000"), ("나간 돈", "-117,400")]);
    // 칸이 틀리면(시작일이 늦음) 알리고, 없으면 한 줄
    let f = found("from=2026-12-28&to=2026-12-01");
    assert_eq!(f["found"]["error"], "ledger_invalid");
    let html = get(s.served, "/ledger/find?from=2026-12-28&to=2026-12-01").text();
    assert!(html.contains("시작일은 종료일보다 앞"), "{html}");
    assert!(get(s.served, &format!("/ledger/find?q={}", enc("없는 가게"))).text().contains("찾은 내역이 없습니다."));

    // HTML: 주소로 보내는 찾기 양식(찾기 칸은 값 그대로, 거름이 있으면 「더보기」 펼침과 「모두 지우기」), 줄 전체가 링크
    let html = get(s.served, &format!("/ledger/find?q={}&min=50000", enc("원두"))).text();
    assert!(html.contains("<form class=\"edit\" method=\"get\" action=\"/ledger/find\" role=\"search\""), "{html}");
    assert!(html.contains("type=\"search\" name=\"q\" value=\"원두\""));
    assert!(html.contains("data-role=\"bunch\" data-code=\"more\" open"));
    assert!(html.contains("href=\"/ledger/find\"") && html.contains("모두 지우기"));
    assert!(html.contains("<a class=\"lrow mrow\" href=\"/ledger/txn/7803\""));
    let html = get(s.served, &format!("/ledger/find?q={}", enc("원두"))).text();
    assert!(html.contains("data-role=\"bunch\" data-code=\"more\">"), "말만 넣었으면 더보기는 접힘");
    let md = get(s.served, &format!("/ledger/find.md?q={}", enc("원두"))).text();
    assert!(md.contains("원두 상회") && md.contains("/ledger/txn/7803"), "{md}");
}

/// 양식의 숨은 칸 `key` 값.
fn form_key(html: &str, action: &str) -> String {
    let form = html.split("<form").find(|f| f.contains(&format!("action=\"{action}\""))).unwrap_or_else(|| panic!("{action} 양식 없음"));
    let at = form.find("name=\"key\" value=\"").unwrap_or_else(|| panic!("{action} 열쇠 없음")) + "name=\"key\" value=\"".len();
    form[at..at + form[at..].find('"').unwrap()].to_owned()
}

#[test]
fn add_entry_keeps_the_draft_when_posting_is_cut() {
    // 내역 추가는 임시 저장(`/ledger/draft`) 뒤 확정(`/ledger/post`) 두 번 부른다. 그사이 끊기면 임시 저장은 남는데 거절로
    // 돌려주고 친 값을 다시 그려서, 다시 누르면 임시 저장이 하나 더 생겼다(한 번에 확정하면 돈이 두 번 잡힌다)
    let (api, _, calls) = ledger_api();
    let s = site(&api.url(), "");
    let key = form_key(&get(s.served, "/ledger/txns?month=2026-12").text(), "/ledger/txns/add");
    let form = format!("key={key}&amount=12000&date=2026-12-27&account=LIA.CARD.A&category=EXP.FOOD&entity=home&memo={CUT_MEMO}");
    let (drafts, posts) = (sent(&calls, "/ledger/draft").len(), sent(&calls, "/ledger/post").len());
    let held = "/ledger/txns?month=2026-12&acc=LIA.CARD.A&ent=home&did=ledger_post_held";
    assert_eq!(location(&post(s.served, "/ledger/txns/add", &form)), held);
    assert_eq!((sent(&calls, "/ledger/draft").len() - drafts, sent(&calls, "/ledger/post").len() - posts), (1, 1));
    // 다시 눌러도 임시 저장을 또 만들지 않는다
    assert_eq!(location(&post(s.served, "/ledger/txns/add", &form)), held);
    assert_eq!(sent(&calls, "/ledger/draft").len() - drafts, 1);
    // 알림은 경고로, 다시 넣지 말라고 한다
    let html = get(s.served, held).text();
    assert!(html.contains("class=\"toast warn\" data-role=\"toast\" data-code=\"ledger_post_held\""), "{html}");
    assert!(html.contains("다시 넣지 말고"), "{html}");
    // .json 은 남은 임시 저장 거래를 준다
    let r = json_post(s.served, "/ledger/txns/add", &form.replace(&format!("key={key}&"), ""));
    let j = r.json();
    assert_eq!((r.status, j["did"].as_str(), j["goto"].as_str()), (200, Some("ledger_post_held"), Some(&format!("/ledger/txn/{CUT}")[..])));
    assert_eq!(j["result"]["state"], "draft");
}

#[test]
fn add_and_receipt_twice_save_once() {
    // 두 번 누름(같은 양식을 두 번 보냄): API 에 열쇠가 없어 거래와 영수증이 둘 생겼다. 양식 열쇠로 한 번만 한다
    let (api, _, calls) = ledger_api();
    let s = site(&api.url(), "");
    let html = get(s.served, "/ledger/txns?month=2026-12").text();
    let key = form_key(&html, "/ledger/txns/add");
    assert_ne!(key, form_key(&get(s.served, "/ledger/txns?month=2026-12").text(), "/ledger/txns/add"), "그릴 때마다 새 열쇠");
    let form = format!("key={key}&amount=12000&date=2026-12-27&account=LIA.CARD.A&category=EXP.FOOD&entity=home");
    let (drafts, posts) = (sent(&calls, "/ledger/draft").len(), sent(&calls, "/ledger/post").len());
    let first = location(&post(s.served, "/ledger/txns/add", &form)).to_owned();
    assert_eq!(first, "/ledger/txns?month=2026-12&acc=LIA.CARD.A&ent=home&did=ledger_added");
    assert_eq!(location(&post(s.served, "/ledger/txns/add", &form)), first, "둘째도 해낸 것으로 돌아간다");
    // 동시에 두 번(첫째가 끝나기 전에 둘째가 옴)
    let other = form.replace(&key, "abcdef0123456789abcdef0123456789");
    std::thread::scope(|sc| {
        let a = sc.spawn(|| post(s.served, "/ledger/txns/add", &other).status);
        let b = sc.spawn(|| post(s.served, "/ledger/txns/add", &other).status);
        assert_eq!((a.join().unwrap(), b.join().unwrap()), (303, 303));
    });
    assert_eq!(sent(&calls, "/ledger/draft").len() - drafts, 2, "열쇠 둘에 거래 둘");
    assert_eq!(sent(&calls, "/ledger/post").len() - posts, 2);
    // 받지 않은 양식은 열쇠를 놓는다: 고쳐서 다시 보내면 넣는다
    let fixed = "key=fedcba9876543210fedcba9876543210&amount=5000&date=2026-12-27&account=LIA.CARD.A&category=EXP.FOOD";
    assert_eq!(post(s.served, "/ledger/txns/add", &fixed.replace("5000", "abc")).status, 400);
    assert_eq!(location(&post(s.served, "/ledger/txns/add", fixed)), "/ledger/txns?month=2026-12&acc=LIA.CARD.A&ent=&did=ledger_added");
    assert_eq!(sent(&calls, "/ledger/draft").len() - drafts, 3);
    // 열쇠 없는 요청(봇 글, 옛 양식)은 그대로 한다
    assert_eq!(post(s.served, "/ledger/txns/add", &form.replace(&format!("key={key}&"), "")).status, 303);
    assert_eq!(sent(&calls, "/ledger/draft").len() - drafts, 4);

    // 영수증: 양식 열쇠가 같으면 한 장만
    let html = get(s.served, "/ledger/txn/7001").text();
    let key = form_key(&html, "/ledger/txn/7001/receipts");
    let mut mh: Vec<(&str, &str)> = served_headers();
    mh.push(("Origin", "https://mac.example:8769"));
    mh.push(("Content-Type", "multipart/form-data; boundary=----testb0undary"));
    mh.push(("Accept", "text/html"));
    let mut body = format!("------testb0undary\r\nContent-Disposition: form-data; name=\"key\"\r\n\r\n{key}\r\n").into_bytes();
    body.extend(multipart("----testb0undary", "scan.jpg", "image/jpeg", &[0xff, 0xd8]));
    let n = sent(&calls, "/ledger/receipt").len();
    for _ in 0..2 {
        let r = request(s.served, "POST", "/ledger/txn/7001/receipts", Some(&body), &mh);
        assert_eq!(location(&r), "/ledger/txn/7001?did=ledger_receipt");
    }
    assert_eq!(sent(&calls, "/ledger/receipt").len() - n, 1);
}
