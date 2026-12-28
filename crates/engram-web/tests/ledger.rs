//! 회계 첫 묶음: 받은 내역(`/ledger/inbox`)과 월 마감(`/ledger/close`), 메뉴의 회계 칸, 쓰기(확정, 같은 거래, 제외, 연결,
//! 한 번에 확정과 취소, 마감과 마감 취소). 둘째 묶음: 검토(`/ledger/review`), 거래 하나(`/ledger/txn/N`, 고치기, 취소, 영수증),
//! 잔액(`/ledger/balances`). 사람은 serve 문의 사람 기기(phone), 봇은 토큰으로 보낸다. 장부 자료는 지어낸 것이다.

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
    // 옛 화면 링크 줄(새 화면에 아직 없는 회계 화면). 검토와 잔액은 새 화면에 있으니 없다
    let old: Vec<&str> = v["old"].as_array().unwrap().iter().map(|o| o["href"].as_str().unwrap()).collect();
    assert_eq!(
        old,
        [
            "https://old.example:8769/ledger",
            "https://old.example:8769/ledger/find",
            "https://old.example:8769/ledger/report",
            "https://old.example:8769/ledger/accounts"
        ]
    );
    // 화면 칩: 받은 내역, 검토, 잔액, 마감(지금 화면만 건수)
    let nav: Vec<&str> = v["nav"].as_array().unwrap().iter().map(|c| c["href"].as_str().unwrap()).collect();
    assert_eq!(nav, ["/ledger/inbox", "/ledger/review", "/ledger/balances", "/ledger/close"]);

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
    assert!(html.contains("href=\"https://old.example:8769/ledger/find\""));
    assert!(!html.contains("href=\"https://old.example:8769/ledger/review\""));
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
