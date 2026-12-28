//! 회계 넷째 묶음: 계정(`/ledger/accounts`). 계정 목록(종류마다, 보관한 계정), 계정 추가, 고치기, 보관과 보관 해제,
//! 개인/사업 목록과 추가, 빈 장부의 시작 세트. 가짜 API 는 계정과 개인/사업을 들고 있어 쓰기 뒤 다시 읽은 화면을 본다.
//! 장부 자료는 지어낸 것이다.

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

struct Book {
    accounts: Vec<Value>,
    entities: Vec<Value>,
}

fn acc(code: &str, name: &str, kind: &str, lines: i64) -> Value {
    json!({"code": code, "name": name, "type": kind, "institution": null, "holder": null, "archived": false, "vat": null, "lines": lines})
}

fn sample() -> Book {
    let mut bank = acc("AST.BANK.MAIN", "생활 통장", "asset", 12);
    bank["institution"] = json!("예시 은행");
    let mut old = acc("EXP.OLD", "옛 분류", "expense", 4);
    old["archived"] = json!(true);
    let mut vat = acc("LIA.VAT", "부가세 예수금", "liability", 2);
    vat["vat"] = json!("output");
    Book {
        accounts: vec![
            bank,
            acc("LIA.CARD.A", "예시 카드", "liability", 8),
            vat,
            acc("EQ.OPEN", "기초 잔액", "equity", 1),
            acc("INC.SALES", "매출", "income", 5),
            acc("EXP.FOOD", "식비", "expense", 9),
            acc("EXP.NEW", "새 분류", "expense", 0),
            acc("EXP.X.MIGRATE.HOLD", "이관 보류", "expense", 3),
            old,
        ],
        entities: vec![
            json!({"code": "home", "name": "개인", "kind": "household", "biz_reg_no": null, "archived": false}),
            json!({"code": "biz", "name": "가게", "kind": "business", "biz_reg_no": null, "archived": false}),
            json!({"code": "biz2", "name": "접은 가게", "kind": "business", "biz_reg_no": null, "archived": true}),
        ],
    }
}

/// 계정 쓰기(DB `ledger.account_put` 처럼): 새 계정은 같은 코드나 보관 안 한 같은 종류, 같은 이름이면 account_taken,
/// 코드가 없으면 종류 머리 + U + 번호. 고칠 때 거래 줄이 있는 계정의 종류를 바꾸면 account_in_use. 보내지 않은 칸은 그대로.
fn account_put(book: &mut Book, b: &Value) -> Reply {
    let reject = |st: u16, e: &str| Reply::json(st, &json!({"error": e}));
    let name = b["name"].as_str().unwrap_or("").trim().to_owned();
    let kind = b["type"].as_str().unwrap_or("").to_owned();
    if name.is_empty() || !["asset", "liability", "equity", "income", "expense"].contains(&kind.as_str()) {
        return reject(400, "invalid_change");
    }
    let new = b["new"] == json!(true);
    let mut code = b["code"].as_str().unwrap_or("").to_owned();
    if new && code.is_empty() {
        let head = match kind.as_str() {
            "asset" => "AST.U",
            "liability" => "LIA.U",
            "equity" => "EQ.U",
            "income" => "INC.U",
            _ => "EXP.U",
        };
        code = (1..).map(|k| format!("{head}{k}")).find(|c| !book.accounts.iter().any(|a| a["code"] == *c)).unwrap();
    }
    let at = book.accounts.iter().position(|a| a["code"] == code.as_str());
    if new
        && (at.is_some()
            || book.accounts.iter().any(|a| a["type"] == kind.as_str() && a["archived"] == false && a["name"] == name.as_str()))
    {
        return reject(409, "account_taken");
    }
    match at {
        Some(i) => {
            let a = &mut book.accounts[i];
            if a["type"] != kind.as_str() && a["lines"].as_i64().unwrap_or(0) > 0 {
                return reject(400, "account_in_use");
            }
            a["name"] = json!(name);
            a["type"] = json!(kind);
            for k in ["institution", "holder", "archived"] {
                if let Some(v) = b.get(k) {
                    a[k] = if v.is_null() && k == "archived" { json!(false) } else { v.clone() };
                }
            }
            Reply::json(200, a)
        }
        None => {
            let mut a = acc(&code, &name, &kind, 0);
            a["institution"] = b.get("institution").cloned().unwrap_or(Value::Null);
            book.accounts.push(a.clone());
            Reply::json(200, &a)
        }
    }
}

fn book_api(book: Book) -> (Fake, Calls) {
    let calls: Calls = Arc::new(Mutex::new(Vec::new()));
    let record = calls.clone();
    let book = Arc::new(Mutex::new(book));
    let fake = Fake::start(move |r| {
        let path = r.path.split('?').next().unwrap_or("").to_owned();
        if !path.starts_with("/ledger/") {
            return Some(Reply::json(404, &json!({"error": "no_route"})));
        }
        let auth = r.header("Authorization").map(str::to_owned);
        if auth.as_deref() != Some(&format!("Bearer {OWNER_TOKEN}")[..]) {
            return Some(Reply::json(403, &json!({"error": "token_scope"})));
        }
        let mut book = book.lock().unwrap();
        if r.method != "GET" {
            let body = r.json();
            record.lock().unwrap().push((r.method.clone(), r.path.clone(), auth, body.clone()));
            return Some(match path.as_str() {
                "/ledger/account" => account_put(&mut book, &body),
                "/ledger/entity" => {
                    let e =
                        json!({"code": body["code"], "name": body["name"], "kind": body["kind"], "biz_reg_no": null, "archived": false});
                    book.entities.retain(|x| x["code"] != body["code"]);
                    book.entities.push(e.clone());
                    Reply::json(200, &e)
                }
                _ => Reply::json(404, &json!({"error": "no_route"})),
            });
        }
        let all = r.path.contains("archived=1");
        Some(match path.as_str() {
            "/ledger/accounts" => {
                Reply::json(200, &Value::Array(book.accounts.iter().filter(|a| all || a["archived"] == false).cloned().collect()))
            }
            "/ledger/entities" => Reply::json(200, &Value::Array(book.entities.clone())),
            _ => Reply::json(404, &json!({"error": "no_route"})),
        })
    });
    (fake, calls)
}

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

fn location(r: &Resp) -> String {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap().to_owned()
}

fn sent(calls: &Calls, path: &str) -> Vec<Value> {
    calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "POST" && p == path).map(|(_, _, _, b)| b.clone()).collect()
}

fn names(rows: &Value) -> Vec<&str> {
    rows.as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect()
}

#[test]
fn accounts_list_by_kind_with_kept_and_entities() {
    let (api, _) = book_api(sample());
    let s = site(&api.url(), "");
    let v = get_json(s.served, "/ledger/accounts.json");
    assert_eq!(v["page"], "accounts");
    let a = &v["accounts"];
    // 종류 차례는 옛 화면과 같다(지출, 수입, 자산, 부채, 자본)
    let kinds: Vec<&str> = a["groups"].as_array().unwrap().iter().map(|g| g["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["expense", "income", "asset", "liability", "equity"]);
    assert_eq!(names(&a["groups"][0]["accounts"]), ["식비", "새 분류", "이관 보류"]);
    assert_eq!(names(&a["archived"]), ["옛 분류"]);
    assert!(a["starter"].is_null(), "계정이 있으면 시작 세트가 없다");
    // 이관 보류 계정은 고치지 않는다
    let held = &a["groups"][0]["accounts"][2];
    assert_eq!(held["held"], true);
    assert_eq!(held["actions"], json!([]));
    // 개인/사업은 보관한 것을 빼고 보인다
    let ents: Vec<&str> = a["entities"].as_array().unwrap().iter().map(|e| e["code"].as_str().unwrap()).collect();
    assert_eq!(ents, ["home", "biz"]);
    // 칩 맨 끝이 계정이고 지금 화면이다. 옛 화면 링크 줄은 이제 없다
    let nav: Vec<&str> = v["nav"].as_array().unwrap().iter().map(|c| c["href"].as_str().unwrap()).collect();
    assert_eq!(nav.last(), Some(&"/ledger/accounts"));
    assert_eq!(v["old"], json!([]));

    let html = get(s.served, "/ledger/accounts").text();
    assert!(html.contains("data-role=\"ledger\" data-code=\"accounts\""), "{html}");
    for sec in ["ledger-account-add", "ledger-accounts", "ledger-kept", "ledger-ents"] {
        assert!(html.contains(&format!("data-section=\"{sec}\"")), "{sec}");
    }
    assert!(!html.contains("data-section=\"ledger-starter\""));
    // 계정 추가와 보관한 계정은 접혀 있다. 종류 묶음은 펼쳐 둔다
    assert!(html.contains("data-role=\"bunch\" data-code=\"account-add\">"));
    assert!(html.contains("data-role=\"bunch\" data-code=\"kept\">"));
    assert!(html.contains("data-role=\"bunch\" data-code=\"expense\" open"));
    // 줄은 누르면 펼친다. 거래가 있는 계정은 종류를 숨은 칸으로 보내고 없는 계정은 고른다
    assert!(html.contains("data-role=\"fold-row\" data-id=\"AST.BANK.MAIN\""), "{html}");
    assert!(html.contains("<input type=\"hidden\" name=\"type\" value=\"asset\">"));
    assert!(html.contains("사용 12회") && html.contains("미사용") && html.contains("부가세예수금"));
    assert!(html.contains("action=\"/ledger/accounts/save\"") && html.contains("action=\"/ledger/accounts/keep\""));
    assert!(html.contains(">보관 해제<") && html.contains(">보관<"));
    assert!(!html.contains("href=\"https://old.example:8769/ledger/accounts\""), "옛 화면 링크가 없다");
    assert!(!html.contains(">EXP.") && !html.contains(">AST."), "계정 코드를 글로 보이지 않는다");
    let md = get(s.served, "/ledger/accounts.md").text();
    assert!(
        md.contains("## 보관한 계정 1") && md.contains("POST /ledger/accounts/add") && md.contains("POST /ledger/entities/add"),
        "{md}"
    );

    // 봇은 못 본다. 이 맥 안 문(보기만)에는 쓰는 단추가 없다
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = request(s.local, "GET", "/ledger/accounts.json", None, &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["blocks"][0]["code"].as_str()), (403, Some("human_only")), "{}", r.text());
    let html = request(s.local, "GET", "/ledger/accounts", None, &[]).text();
    assert!(html.contains("data-code=\"accounts\"") && !html.contains("data-action=\"ledger_"), "{html}");
}

#[test]
fn account_writes_reach_the_api() {
    let (api, calls) = book_api(sample());
    let s = site(&api.url(), "");
    // 추가: 코드는 DB 가 짓는다. 기관이 비면 null
    let r = post(s.served, "/ledger/accounts/add", "name=%EB%B0%98%EB%A0%A4%EA%B2%AC&type=expense&institution=");
    assert_eq!(location(&r), "/ledger/accounts?did=ledger_account_added");
    assert_eq!(
        sent(&calls, "/ledger/account")[0],
        json!({"new": true, "name": "반려견", "type": "expense", "institution": null, "actor": "user"})
    );
    let v = get_json(s.served, "/ledger/accounts.json");
    assert!(names(&v["accounts"]["groups"][0]["accounts"]).contains(&"반려견"));
    let html = get(s.served, "/ledger/accounts?did=ledger_account_added").text();
    assert!(html.contains("계정을 추가했습니다."), "{html}");
    // 같은 종류에 같은 이름은 거절, 이름이 비면 API 에 가기 전에 거절
    let r = post(s.served, "/ledger/accounts/add", "name=%EC%8B%9D%EB%B9%84&type=expense");
    assert_eq!(location(&r), "/ledger/accounts?say=ledger_account_taken");
    assert!(get(s.served, "/ledger/accounts?say=ledger_account_taken").text().contains("같은 종류에 같은 이름의 계정이 있습니다."));
    let before = sent(&calls, "/ledger/account").len();
    assert_eq!(location(&post(s.served, "/ledger/accounts/add", "name=+&type=expense")), "/ledger/accounts?say=ledger_need_name");
    assert_eq!(location(&post(s.served, "/ledger/accounts/add", "name=x&type=cash")), "/ledger/accounts?say=ledger_bad_type");
    assert_eq!(sent(&calls, "/ledger/account").len(), before);

    // 고치기: 이름, 기관, 명의. 빈 명의는 null(비움)
    let r = post(
        s.served,
        "/ledger/accounts/save",
        "code=AST.BANK.MAIN&name=%EC%83%9D%ED%99%9C%EB%B9%84+%ED%86%B5%EC%9E%A5&type=asset&institution=%EC%98%88%EC%8B%9C+%EC%9D%80%ED%96%89&holder=",
    );
    assert_eq!(location(&r), "/ledger/accounts?did=ledger_account_saved");
    let last = sent(&calls, "/ledger/account").pop().unwrap();
    assert_eq!(
        last,
        json!({"code": "AST.BANK.MAIN", "name": "생활비 통장", "type": "asset", "institution": "예시 은행", "holder": null, "actor": "user"})
    );
    // 거래가 있는 계정의 종류를 바꾸면 API 가 막는다
    let r = post(s.served, "/ledger/accounts/save", "code=EXP.FOOD&name=%EC%8B%9D%EB%B9%84&type=income");
    assert_eq!(location(&r), "/ledger/accounts?say=ledger_account_in_use");
    // 거래 없는 계정은 바꾼다
    let r = post(s.served, "/ledger/accounts/save", "code=EXP.NEW&name=%EC%83%88+%EC%88%98%EC%9E%85&type=income");
    assert_eq!(location(&r), "/ledger/accounts?did=ledger_account_saved");
    // 이관 보류 계정은 화면이 거절한다
    let r = post(s.served, "/ledger/accounts/save", "code=EXP.X.MIGRATE.HOLD&name=x&type=expense");
    assert_eq!(location(&r), "/ledger/accounts?say=ledger_invalid");

    // 보관: 이름과 종류는 API 에서 다시 읽어 보낸다(화면 칸을 믿지 않는다)
    let r = post(s.served, "/ledger/accounts/keep", "code=LIA.CARD.A&keep=1&name=%EB%B0%94%EA%BF%88");
    assert_eq!(location(&r), "/ledger/accounts?did=ledger_account_kept");
    let last = sent(&calls, "/ledger/account").pop().unwrap();
    assert_eq!(last, json!({"code": "LIA.CARD.A", "name": "예시 카드", "type": "liability", "archived": true, "actor": "user"}));
    let v = get_json(s.served, "/ledger/accounts.json");
    assert!(names(&v["accounts"]["archived"]).contains(&"예시 카드"));
    let r = post(s.served, "/ledger/accounts/keep", "code=LIA.CARD.A&keep=0");
    assert_eq!(location(&r), "/ledger/accounts?did=ledger_account_back");
    assert_eq!(sent(&calls, "/ledger/account").pop().unwrap()["archived"], false);
    assert_eq!(location(&post(s.served, "/ledger/accounts/keep", "code=NONE.X&keep=1")), "/ledger/accounts?say=ledger_not_found");
    assert_eq!(location(&post(s.served, "/ledger/accounts/keep", "code=EXP.FOOD&keep=2")), "/ledger/accounts?say=bad_form");

    // 개인/사업 추가: 코드는 종류 머리에 아직 안 쓴 번호(보관한 biz2 까지 피한다)
    let r = post(s.served, "/ledger/entities/add", "name=%EB%91%98%EC%A7%B8+%EA%B0%80%EA%B2%8C&kind=business");
    assert_eq!(location(&r), "/ledger/accounts?did=ledger_entity_added");
    assert_eq!(sent(&calls, "/ledger/entity")[0], json!({"code": "biz3", "name": "둘째 가게", "kind": "business", "actor": "user"}));
    // 보관 안 한 같은 이름은 거절, 배우자 사업은 추가 칸에서 고르지 않는다
    assert_eq!(
        location(&post(s.served, "/ledger/entities/add", "name=%EA%B0%9C%EC%9D%B8&kind=household")),
        "/ledger/accounts?say=ledger_entity_taken"
    );
    assert_eq!(location(&post(s.served, "/ledger/entities/add", "name=x&kind=spouse_business")), "/ledger/accounts?say=ledger_bad_type");
    assert_eq!(sent(&calls, "/ledger/entity").len(), 1);

    // 계정이 있으면 시작 세트는 만들지 않는다
    assert_eq!(location(&post(s.served, "/ledger/accounts/starter", "")), "/ledger/accounts?say=ledger_started");

    // .json 으로 물으면 결과를 바로 준다
    let mut h = served_form();
    h.retain(|(k, _)| *k != "Accept");
    h.push(("Accept", "application/json"));
    let r = request(s.served, "POST", "/ledger/accounts/add", Some("name=%EB%B3%B4%ED%97%98&type=expense".as_bytes()), &h);
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["did"], "ledger_account_added");

    // 봇은 쓰지 못한다
    let bot = format!("Bearer {BOT_TOKEN}");
    let before = sent(&calls, "/ledger/account").len();
    let r = request(
        s.local,
        "POST",
        "/ledger/accounts/add",
        Some(b"name=x&type=expense"),
        &[("Authorization", &bot), ("Content-Type", "application/x-www-form-urlencoded"), ("Accept", "application/json")],
    );
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{}", r.text());
    assert_eq!(sent(&calls, "/ledger/account").len(), before);
}

#[test]
fn empty_book_starts_with_the_starter_set() {
    let mut old = acc("AST.BANK", "옛 통장", "asset", 0);
    old["archived"] = json!(true);
    let (api, calls) = book_api(Book { accounts: vec![old], entities: vec![] });
    let s = site(&api.url(), "");
    let html = get(s.served, "/ledger/accounts").text();
    assert!(html.contains("data-section=\"ledger-starter\""), "{html}");
    assert!(html.contains("action=\"/ledger/accounts/starter\""));
    assert!(html.contains("통장, 현금, 카드, 식비"));
    assert!(html.contains("개인/사업이 없습니다."));
    let r = post(s.served, "/ledger/accounts/starter", "");
    // 보관한 같은 코드(AST.BANK)는 건너뛴다: 13개 가운데 12개
    assert_eq!(location(&r), "/ledger/accounts?did=ledger_started_set&n=12");
    assert!(get(s.served, &location(&r)).text().contains("계정 12개를 만들었습니다."));
    let made = sent(&calls, "/ledger/account");
    assert_eq!(made.len(), 13);
    assert_eq!(made[0], json!({"new": true, "code": "AST.BANK", "name": "통장", "type": "asset", "actor": "user"}));
    assert_eq!(sent(&calls, "/ledger/entity"), [json!({"code": "home", "name": "개인", "kind": "household", "actor": "user"})]);
    let v = get_json(s.served, "/ledger/accounts.json");
    assert!(v["accounts"]["starter"].is_null());
    assert_eq!(v["accounts"]["groups"].as_array().unwrap().len(), 4, "지출, 수입, 자산, 부채");
    // 두 번째는 만들지 않는다
    assert_eq!(location(&post(s.served, "/ledger/accounts/starter", "")), "/ledger/accounts?say=ledger_started");
}

#[test]
fn a_double_press_adds_one_account() {
    // 계정 추가 양식에는 숨은 열쇠가 있고, 같은 열쇠로 두 번 오면 둘째는 API 에 가지 않고 첫째의 답을 받는다
    // (그러지 않으면 둘째가 「같은 이름의 계정이 있습니다」로 거절돼 보였다). 개인/사업 추가와 시작 세트도 같다
    let (api, calls) = book_api(sample());
    let s = site(&api.url(), "");
    let html = get(s.served, "/ledger/accounts").text();
    assert_eq!(html.matches("name=\"key\"").count(), 2, "계정 추가와 개인/사업 추가 {html}");
    let body = "key=doublepress01&name=%EB%B0%98%EB%A0%A4%EA%B2%AC&type=expense";
    for _ in 0..2 {
        assert_eq!(location(&post(s.served, "/ledger/accounts/add", body)), "/ledger/accounts?did=ledger_account_added");
    }
    assert_eq!(sent(&calls, "/ledger/account").len(), 1);
    let body = "key=doublepress02&name=%EB%91%98%EC%A7%B8+%EA%B0%80%EA%B2%8C&kind=business";
    for _ in 0..2 {
        assert_eq!(location(&post(s.served, "/ledger/entities/add", body)), "/ledger/accounts?did=ledger_entity_added");
    }
    assert_eq!(sent(&calls, "/ledger/entity").len(), 1);
}
