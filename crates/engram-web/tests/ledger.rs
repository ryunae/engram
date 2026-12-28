//! 회계 첫 묶음: 받은 내역(`/ledger/inbox`)과 월 마감(`/ledger/close`), 메뉴의 회계 칸, 쓰기(확정, 같은 거래, 제외, 연결,
//! 한 번에 확정과 취소, 마감과 마감 취소). 사람은 serve 문의 사람 기기(phone), 봇은 토큰으로 보낸다. 장부 자료는 지어낸 것이다.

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
    assert_eq!(same["same"]["href"], format!("https://old.example:8769/ledger/txn/{SAME_TXN}"));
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
    // 옛 화면 링크 줄(새 화면에 아직 없는 회계 화면)
    let old: Vec<&str> = v["old"].as_array().unwrap().iter().map(|o| o["href"].as_str().unwrap()).collect();
    assert!(old.contains(&"https://old.example:8769/ledger/review") && old.contains(&"https://old.example:8769/ledger/balances"));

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
    assert!(html.contains("href=\"https://old.example:8769/ledger/review\""));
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

    // 막힌 달: 막는 것마다 수와 푸는 곳(옛 화면). 영수증 없는 사업 비용은 거래마다 옛 화면 거래로
    let v = get_json(s.served, &format!("/ledger/close.json?month={BLOCKED}"));
    let c = &v["close"];
    assert_eq!((c["ok"].as_bool(), c["action"].is_null()), (Some(false), true));
    assert!(c["why"].as_str().unwrap().contains("막는 것"));
    let drafts = check(c, "drafts");
    assert_eq!((drafts["count"].as_i64(), drafts["fix"]["href"].as_str()), (Some(1), Some("https://old.example:8769/ledger/review")));
    assert_eq!(check(c, "needs_review")["bad"], false);
    let rc = check(c, "missing_receipts");
    assert_eq!(rc["count"], 2);
    let lines: Vec<&str> = rc["lines"].as_array().unwrap().iter().map(|l| l["href"].as_str().unwrap()).collect();
    assert_eq!(lines, ["https://old.example:8769/ledger/txn/7001", "https://old.example:8769/ledger/txn/7002"]);
    assert!(rc["lines"][1]["text"].as_str().unwrap().contains("거래처 없음") || rc["lines"][1]["text"].as_str().unwrap().contains("11.12"));
    let bal = check(c, "balance_mismatch");
    assert_eq!((bal["count"].as_i64(), bal["fix"]["href"].as_str()), (Some(1), Some("https://old.example:8769/ledger/balances")));
    assert!(bal["lines"][0]["text"].as_str().unwrap().contains("생활 통장"));
    // 남은 받은 내역은 새 화면 받은 내역으로
    let inbox = c["notes"].as_array().unwrap().iter().find(|n| n["code"] == "inbox_new").unwrap();
    assert_eq!(inbox["fix"]["href"], "/ledger/inbox");
    // HTML: 막는 줄은 경고 표시, 마감 단추는 누를 수 없다
    let html = get(s.served, &format!("/ledger/close?month={BLOCKED}")).text();
    assert!(html.contains("data-role=\"ledger-check\" data-code=\"missing_receipts\" data-count=\"2\""), "{html}");
    assert!(html.contains("href=\"https://old.example:8769/ledger/txn/7001\""));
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
