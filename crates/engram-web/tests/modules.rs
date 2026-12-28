//! 연결(`/modules`)과 바깥 모듈 화면(`/modules/<이름>`) 시험: 세 형식, 상태(켜짐, 연결 전, 꺼짐, 준비 중, 설정에 없음),
//! 켜진 모듈의 메뉴 칸(켜면 생기고 끄면 사라짐, 연결 전은 경고 그림), 론도 스위치(주인 기기만, 봇과 맥 안 문은 못 함),
//! 켜고 끈 뒤 돌아갈 곳, 메뉴를 읽는 때(HTML 한 쪽 전체만). 예시 자료는 지어낸 것이다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

fn post(port: u16, path: &str, body: &str, headers: &[(&str, &str)]) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), headers)
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

fn page(port: u16, path: &str) -> Value {
    request(port, "GET", path, None, &served_headers()).json()
}

fn html(port: u16, path: &str) -> String {
    request(port, "GET", path, None, &served_headers()).text()
}

fn blocks(v: &Value) -> &Vec<Value> {
    v["blocks"].as_array().unwrap()
}

fn card(v: &Value, name: &str) -> Value {
    blocks(v).iter().find(|b| b["role"] == "module" && b["name"] == name).unwrap().clone()
}

fn codes(v: &Value) -> Vec<&str> {
    blocks(v).iter().filter(|b| b["role"] == "notice").map(|b| b["code"].as_str().unwrap()).collect()
}

fn fields(c: &Value) -> Vec<(String, String)> {
    c["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["name"].as_str().unwrap().to_owned(), f["value"].as_str().unwrap().to_owned()))
        .collect()
}

fn pair(k: &str, v: &str) -> (String, String) {
    (k.to_owned(), v.to_owned())
}

/// 메뉴의 론도 칸(위 막대와 폰 아래 막대가 같은 칸이다).
/// 론도 메뉴 칸. 안쪽 모듈(회계, 원고)이 켜져 있어 모듈 칸이 셋이라 폰에서는 첫 칸 뒤를 접는다(`fold`, 「모듈」 칸으로 간다).
const RONDO_TAB: &str = "href=\"/modules/rondo\" data-role=\"tab\" data-module=\"rondo\"";

/// API 의 연결 켜고 끄기 부름(Authorization, 본문).
fn switches(calls: &Calls) -> Vec<(Option<String>, Value)> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == "POST" && p == "/rondo/switch")
        .map(|(_, _, a, b)| (a.clone(), b.clone()))
        .collect()
}

/// 론도 상태 읽기(`GET /rondo`) 수.
fn state_reads(seen: &Seen) -> usize {
    seen.lock().unwrap().iter().filter(|(p, _)| p == "/rondo").count()
}

#[test]
fn links_page_in_three_formats() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let v = page(s.served, "/modules.json");
    assert!(codes(&v).is_empty(), "{v}");
    // 론도: 꺼짐, 스위치(켜는 동작), 지금 엔그램에 있는 정보만
    let r = card(&v, "rondo");
    assert_eq!((r["title"].as_str(), r["text"].as_str()), (Some("론도"), Some("개발 일을 맡아 진행")));
    assert_eq!((r["state"].as_str(), r["state_text"].as_str(), r["in_menu"].as_bool()), (Some("off"), Some("꺼짐"), Some(false)));
    assert_eq!(r["href"], "/modules/rondo");
    let door = &r["door"];
    assert_eq!((door["open"].as_bool(), door["tokens"].as_i64(), door["marked"].as_i64()), (Some(false), Some(1), Some(3)));
    assert_eq!(door["last_read"], "12:10", "읽은 때는 서울 시각으로");
    assert_eq!(door["until"], "2027년 12월 28일");
    assert_eq!(door["action"]["name"], "module");
    assert_eq!(door["action"]["path"], "/modules/rondo");
    assert_eq!(door["action"]["fields"], json!({"on": "1", "back": "/modules"}));
    assert_eq!(
        fields(&r),
        [pair("켜면 나갈 것", "론도 태그를 단 확정 기억 3개"), pair("토큰", "1개, 2027년 12월 28일까지"), pair("마지막 읽음", "12:10")]
    );
    assert!(r["rule"].as_str().unwrap().contains("이미 넘어간 글은 돌아오지 않습니다"), "{r}");
    // 리베레토: 보내는 연결. 꺼짐, 스위치, 받는 곳과 토큰(값이 아니라 있는지만), 보낸 글 수
    let l = card(&v, "libretto");
    assert_eq!((l["state"].as_str(), l["state_text"].as_str(), l["in_menu"].as_bool()), (Some("off"), Some("꺼짐"), Some(false)));
    assert_eq!(l["door"]["action"]["fields"], json!({"on": "1", "back": "/modules"}));
    assert_eq!(l["door"]["send"]["ready"], true);
    assert_eq!(
        fields(&l),
        [
            pair("켜면 나갈 것", "노트에서 직접 보낸 글만"),
            pair("보내는 곳", LIB_SITE),
            pair("토큰", "있음"),
            pair("보낸 글", "0개"),
            pair("마지막 보냄", "아직 없음")
        ]
    );
    assert!(l["rule"].as_str().unwrap().contains("다시 켜도 저절로 나가지 않습니다"), "{l}");
    // 안쪽 모듈(설정에 [modules] 가 없으면 모두 켜짐). 론도는 위 카드에 있다
    let inner = blocks(&v).iter().find(|b| b["role"] == "modules").unwrap();
    let names: Vec<(&str, bool)> =
        inner["modules"].as_array().unwrap().iter().map(|m| (m["name"].as_str().unwrap(), m["on"] == true)).collect();
    assert_eq!(names.len(), 4, "{names:?}");
    assert!(names.iter().all(|(n, on)| *on && *n != "rondo"), "{names:?}");

    // HTML: 위 막대의 「연결」이 열림, 카드 둘, 스위치는 론도만, 꺼졌으니 메뉴 칸 없음
    let h = html(s.served, "/modules");
    assert!(h.contains("<a class=\"lk cn\" href=\"/modules\" data-role=\"links\" aria-current=\"page\">"), "{h}");
    assert!(h.contains("data-role=\"module\" data-module=\"rondo\" data-state=\"off\""), "{h}");
    assert!(h.contains("data-role=\"module\" data-module=\"libretto\" data-state=\"off\""), "{h}");
    assert_eq!(h.matches("data-role=\"switch\"").count(), 2, "{h}");
    assert!(h.contains("<span class=\"sl\">리베레토 연결</span>"), "{h}");
    assert!(h.contains("<form class=\"act\" method=\"post\" action=\"/modules/rondo\">"), "{h}");
    assert!(h.contains("<span class=\"sl\">론도 연결</span>"), "{h}");
    assert!(h.contains("data-role=\"door\" data-state=\"shut\""), "{h}");
    assert!(!h.contains(RONDO_TAB), "{h}");
    assert!(!h.contains("data-role=\"module-open\""), "꺼진 모듈은 화면 열기가 없다");
    // .md: 카드마다 제목과 칸, 동작 표
    let md = request(s.served, "GET", "/modules.md", None, &served_headers()).text();
    assert!(md.contains("## 론도 | 꺼짐"), "{md}");
    assert!(md.contains("- 켜면 나갈 것: 론도 태그를 단 확정 기억 3개"), "{md}");
    assert!(md.contains("`POST /modules/rondo` on=1 back=/modules"), "{md}");
    assert!(md.contains("## 리베레토 | 꺼짐"), "{md}");
    assert!(md.contains("## 안쪽 모듈"), "{md}");
    // 다른 화면의 위 막대에도 「연결」이 있다(열린 화면이 아니면 aria-current 없음)
    let h = html(s.served, "/now");
    assert!(h.contains("<a class=\"lk cn\" href=\"/modules\" data-role=\"links\">"), "{h}");
    // 모르는 모듈
    assert_eq!(request(s.served, "GET", "/modules/nope", None, &served_headers()).status, 404);
    assert_eq!(request(s.served, "GET", "/modules/nope.json", None, &served_headers()).status, 404);
}

#[test]
fn turning_rondo_on_adds_its_menu_tab_and_off_takes_it_away() {
    let (api, seen, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    // 켜기: 주인 토큰, 주인 이름표로 API 를 부르고 연결 화면으로 돌아와 알린다
    let r = post(s.served, "/modules/rondo", "on=1&back=%2Fmodules", &served_form());
    assert_eq!(location(&r), "/modules?did=door_open&module=rondo");
    assert_eq!(switches(&calls), [(Some(format!("Bearer {OWNER_TOKEN}")), json!({"on": true, "actor": "user"}))]);
    let h = html(s.served, "/modules?did=door_open&module=rondo");
    assert!(h.contains("'론도' 연결을 켰습니다."), "{h}");
    assert!(h.contains("role=\"switch\" aria-checked=\"true\""), "{h}");
    assert!(h.contains(&format!("<a class=\"tab fold\" {RONDO_TAB}>")), "{h}");
    assert!(h.contains("data-role=\"module-open\""), "{h}");
    let v = page(s.served, "/modules.json");
    let r = card(&v, "rondo");
    assert_eq!((r["state"].as_str(), r["in_menu"].as_bool()), (Some("on"), Some(true)));
    assert_eq!(r["door"]["at"], "13:15");
    assert_eq!(r["door"]["action"]["fields"], json!({"on": "0", "back": "/modules"}), "켜져 있으면 끄는 동작");
    assert_eq!(fields(&r)[..2], [pair("나가는 것", "론도 태그를 단 확정 기억 3개"), pair("들어오는 것", "작업 목록")]);
    assert!(fields(&r).contains(&pair("작업 목록", "아직 없음")), "{r}");
    // 다른 화면에도 메뉴 칸이 생긴다
    let h = html(s.served, "/now");
    assert!(h.contains(&format!("<a class=\"tab fold\" {RONDO_TAB}>")), "{h}");
    let h = html(s.served, "/bots");
    assert!(h.contains(RONDO_TAB), "{h}");

    // 모듈 화면: 머리(연결 설정으로), 론도가 읽는 기억
    let v = page(s.served, "/modules/rondo.json");
    let head = &blocks(&v)[0];
    assert_eq!((head["role"].as_str(), head["state"].as_str()), (Some("module"), Some("on")));
    assert_eq!(codes(&v), ["rondo_board_none"], "작업 목록을 아직 못 읽었다고만 알린다");
    let mems = blocks(&v).iter().find(|b| b["section"] == "rondo-memories").unwrap();
    let list = mems["groups"][0]["rows"].as_array().unwrap();
    let rows: Vec<(&str, &str)> = list.iter().map(|r| (r["id"].as_str().unwrap(), r["href"].as_str().unwrap())).collect();
    assert_eq!(rows, [("502", "/items/502"), ("501", "/items/501")]);
    assert_eq!(list[1]["meta"], json!(["결정"]), "론도, 지식 태그는 빼고 보인다");
    let h = html(s.served, "/modules/rondo");
    assert!(h.contains("<h1>론도</h1>"), "{h}");
    assert!(h.contains("data-role=\"link-settings\""), "{h}");
    assert!(h.contains(&format!("<a class=\"tab fold\" {RONDO_TAB} aria-current=\"page\">")), "{h}");
    assert!(!h.contains("role=\"switch\""), "모듈 화면에서는 켜고 끄지 않는다(연결 설정으로)");
    let md = request(s.served, "GET", "/modules/rondo.md", None, &served_headers()).text();
    assert!(md.contains("## 론도가 읽는 기억"), "{md}");
    assert!(md.contains("새 서버는 러스트로"), "{md}");

    // 끄기(모듈 화면에서 back 을 주면 그리로): 메뉴 칸이 사라지고 주소는 꺼졌다고만 알린다
    let r = post(s.served, "/modules/rondo", "on=0&back=%2Fmodules%2Frondo", &served_form());
    assert_eq!(location(&r), "/modules/rondo?did=door_shut&module=rondo");
    let h = html(s.served, "/modules/rondo?did=door_shut&module=rondo");
    assert!(h.contains("'론도' 연결을 껐습니다."), "{h}");
    assert!(!h.contains(RONDO_TAB), "{h}");
    assert!(h.contains("data-code=\"link_off\""), "{h}");
    let v = page(s.served, "/modules/rondo.json");
    assert_eq!(codes(&v), ["link_off"]);
    assert!(blocks(&v).iter().all(|b| b["section"] != "rondo-memories"), "꺼지면 기억 목록을 보이지 않는다");
    assert!(!html(s.served, "/now").contains(RONDO_TAB));
    // 같은 값을 또 보내면 그대로 둔다. back 이 없으면 연결 화면으로
    let r = post(s.served, "/modules/rondo", "on=0", &served_form());
    assert_eq!(location(&r), "/modules?did=door_same&module=rondo");
    // 아는 화면 밖의 back 은 받지 않는다
    let r = post(s.served, "/modules/rondo", "on=0&back=https%3A%2F%2Fevil.example%2F", &served_form());
    assert_eq!(location(&r), "/modules?did=door_same&module=rondo");
    let r = post(s.served, "/modules/rondo", "on=0&back=%2Fmodules%2Fnope", &served_form());
    assert_eq!(location(&r), "/modules?did=door_same&module=rondo");
    // JSON 으로 켜기(참·거짓도 받는다)
    let mut h = served_headers();
    h.extend([("Origin", "https://mac.example:8769"), ("Content-Type", "application/json"), ("Accept", "application/json")]);
    let r = post(s.served, "/modules/rondo", r#"{"on": true}"#, &h);
    assert_eq!(r.status, 200, "{}", r.text());
    let v = r.json();
    assert_eq!((v["did"].as_str(), v["module"].as_str(), v["open"].as_bool()), (Some("door_open"), Some("rondo"), Some(true)));
    assert!(v["text"].as_str().unwrap().starts_with("'론도' 연결을 켰습니다"), "{v}");
    // 틀린 값, 받는 문이 없는 모듈
    let mut f = served_headers();
    f.extend([
        ("Origin", "https://mac.example:8769"),
        ("Content-Type", "application/x-www-form-urlencoded"),
        ("Accept", "application/json"),
    ]);
    let r = post(s.served, "/modules/rondo", "on=maybe", &f);
    assert_eq!((r.status, r.json()["error"].as_str()), (400, Some("bad_form")));
    let r = post(s.served, "/modules/ledger", "on=1", &served_form());
    assert_eq!(location(&r), "/modules?say=not_door");
    let h = html(s.served, "/modules?say=not_door");
    assert!(h.contains("여기서 켜고 끄는 연결이 아닙니다."), "{h}");
    assert_eq!(switches(&calls).len(), 6, "틀린 요청은 API 까지 가지 않는다");
    assert!(state_reads(&seen) > 0);
}

#[test]
fn on_without_a_token_is_waiting_with_a_warning_tab() {
    let (api, _, _) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let owner = format!("Bearer {OWNER_TOKEN}");
    let r = request(
        api.port,
        "POST",
        "/rondo/_tokens",
        Some(br#"{"n": 0}"#),
        &[("Authorization", owner.as_str()), ("Content-Type", "application/json")],
    );
    assert_eq!(r.status, 200);
    let r = post(s.served, "/modules/rondo", "on=1", &served_form());
    assert_eq!(location(&r), "/modules?did=door_open&module=rondo");
    let r = card(&page(s.served, "/modules.json"), "rondo");
    assert_eq!((r["state"].as_str(), r["state_text"].as_str(), r["in_menu"].as_bool()), (Some("waiting"), Some("연결 전"), Some(true)));
    assert!(fields(&r).contains(&pair("토큰", "없음")), "{r}");
    // 메뉴 칸은 남고 그림이 경고로 바뀐다(글자로도 알린다)
    let h = html(s.served, "/now");
    assert!(h.contains(&format!("<a class=\"tab wn fold\" {RONDO_TAB}>")), "{h}");
    assert!(h.contains("<span class=\"vh\">, 연결 전</span>"), "{h}");
    // 모듈 화면: 무엇이 빠졌고 어떻게 만드는지
    let v = page(s.served, "/modules/rondo.json");
    assert_eq!(codes(&v), ["link_waiting", "rondo_board_none"], "작업 목록 읽기는 토큰과 상관없다");
    let note = blocks(&v).iter().find(|b| b["code"] == "link_waiting").unwrap();
    assert_eq!(note["level"], "warn");
    assert!(note["text"].as_str().unwrap().contains("engram-token --config <설정 파일> --new rondo --scope rondo"), "{note}");
}

#[test]
fn bots_and_the_local_door_cannot_switch_rondo() {
    let (api, seen, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    // 봇: 상태도 보이지 않고(주인만인 읽기) 바꾸지도 못한다. 메뉴 칸을 읽으러 API 를 부르지도 않는다
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = request(s.local, "GET", "/modules.json", None, &[("Authorization", bot.as_str())]);
    let c = card(&r.json(), "rondo");
    assert_eq!((c["state"].as_str(), c["unknown"]["error"].as_str(), c["door"].is_null()), (Some("unknown"), Some("door_hidden"), true));
    let h = request(s.local, "GET", "/now", None, &[("Authorization", bot.as_str()), ("Accept", "text/html")]).text();
    assert!(!h.contains(RONDO_TAB), "{h}");
    assert_eq!(state_reads(&seen), 0);
    let r = post(s.local, "/modules/rondo", "on=1", &[("Authorization", bot.as_str()), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")));
    // 이 맥 안 문(토큰 없음)은 상태만 보이고 누르는 동작이 없다
    let v = request(s.local, "GET", "/modules.json", None, &[]).json();
    let door = card(&v, "rondo")["door"].clone();
    assert_eq!((door["open"].as_bool(), door["action"].is_null()), (Some(false), true));
    let h = request(s.local, "GET", "/modules", None, &[]).text();
    assert!(h.contains("role=\"switch\" aria-checked=\"false\" aria-disabled=\"true\""), "{h}");
    assert!(!h.contains("action=\"/modules/rondo\""), "{h}");
    let origin = format!("http://127.0.0.1:{}", s.local);
    let r = post(s.local, "/modules/rondo", "on=1", &[("Origin", origin.as_str()), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("local_read_only")));
    // 사람 기기 목록 밖 기기도 보기만
    let other = site_as(&api.url(), "", "botbox");
    let r = post(other.served, "/modules/rondo", "on=1", &served_form());
    assert_eq!(r.status, 403);
    assert!(switches(&calls).is_empty());
}

#[test]
fn rondo_left_out_of_the_config_has_no_switch_and_no_menu_reads() {
    let (api, seen, calls) = fake_api_calls(200);
    let s = site(&api.url(), "[modules]\nenabled = [\"work\"]\n");
    let c = card(&page(s.served, "/modules.json"), "rondo");
    assert_eq!((c["state"].as_str(), c["door"].is_null()), (Some("off"), true));
    assert_eq!(fields(&c), [pair("받는 문", "설정 파일의 [modules] enabled 에 없어 켤 수 없습니다")]);
    let h = html(s.served, "/modules");
    assert!(!h.contains("data-role=\"switch\""), "{h}");
    assert!(!html(s.served, "/now").contains(RONDO_TAB));
    assert_eq!(state_reads(&seen), 0, "켤 수 있는 바깥 모듈이 없으면 메뉴 칸을 읽지 않는다");
    assert_eq!(codes(&page(s.served, "/modules/rondo.json")), ["module_not_enabled"]);
    let r = post(s.served, "/modules/rondo", "on=1", &served_form());
    assert_eq!(location(&r), "/modules?say=not_door&module=rondo");
    assert!(switches(&calls).is_empty());
}

#[test]
fn the_menu_is_read_only_for_whole_html_pages() {
    let (api, seen, _) = fake_api_calls(200);
    let s = site(&api.url(), "");
    // .md, .json 은 메뉴가 없다
    let _ = page(s.served, "/now.json");
    let _ = request(s.served, "GET", "/now.md", None, &served_headers());
    assert_eq!(state_reads(&seen), 0);
    // htmx 다시 읽기는 본문만 바꾼다
    let mut h = served_headers();
    h.push(("HX-Request", "true"));
    let r = request(s.served, "GET", "/now", None, &h);
    assert_eq!(r.status, 200);
    assert_eq!(state_reads(&seen), 0);
    // 한 쪽 전체는 한 번(주인 토큰으로)
    let _ = html(s.served, "/now");
    let reads: Vec<Option<String>> = seen.lock().unwrap().iter().filter(|(p, _)| p == "/rondo").map(|(_, a)| a.clone()).collect();
    assert_eq!(reads, [Some(format!("Bearer {OWNER_TOKEN}"))]);
}

/// 가짜 작업실 목록 넣기(시험만, 주인 토큰).
fn set_board(api: &engram_testkit::fake::Fake, board: Value) {
    let owner = format!("Bearer {OWNER_TOKEN}");
    let body = board.to_string();
    let r = request(
        api.port,
        "POST",
        "/rondo/_board",
        Some(body.as_bytes()),
        &[("Authorization", owner.as_str()), ("Content-Type", "application/json")],
    );
    assert_eq!(r.status, 200);
}

fn section<'a>(v: &'a Value, name: &str) -> &'a Value {
    blocks(v).iter().find(|b| b["section"] == name).unwrap_or_else(|| panic!("구역 {name} 없음: {v}"))
}

fn row_list(sec: &Value) -> Vec<Value> {
    sec["groups"].as_array().unwrap().iter().flat_map(|g| g["rows"].as_array().unwrap().clone()).collect()
}

/// 론도 작업 목록 읽기(`GET /rondo/board`, 물음표 뒤까지).
fn board_reads(seen: &Seen) -> Vec<String> {
    seen.lock().unwrap().iter().filter(|(p, _)| p.starts_with("/rondo/board")).map(|(p, _)| p.clone()).collect()
}

#[test]
fn rondo_page_shows_the_workroom_list_in_three_groups() {
    let (api, seen, _) = fake_api_calls(200);
    let s = site(&api.url(), "");
    assert_eq!(location(&post(s.served, "/modules/rondo", "on=1", &served_form())), "/modules?did=door_open&module=rondo");
    set_board(&api, json!({"answer": board_example(), "read_at": "2026-12-28T05:30:00Z", "lines": board_lines_example()}));

    let v = page(s.served, "/modules/rondo.json");
    assert!(codes(&v).is_empty(), "다 읽었으면 알림이 없다: {v}");
    let order: Vec<&str> = blocks(&v).iter().filter_map(|b| b["section"].as_str()).collect();
    assert_eq!(order, ["rondo-me", "rondo-on", "rondo-done", "rondo-memories"]);
    // 나를 기다림: 제목, 저장소, 상태, 단계, 바뀐 때(서울 시각), 작업실의 그 일(같은 창)
    let me = row_list(section(&v, "rondo-me"));
    assert_eq!(me.len(), 1);
    assert_eq!(me[0]["title"], "키로 쓰는 앱 첫 화면");
    assert_eq!(me[0]["meta"], json!(["garden", "승인 기다림", "4단계", "14:20"]));
    assert_eq!((me[0]["href"].as_str(), me[0]["away"].as_bool()), (Some(format!("{ROOM}/#job-1f0c").as_str()), Some(false)));
    assert!(me[0]["actions"].as_array().unwrap().is_empty(), "승인은 작업실에서만 한다");
    // 하는 중: 새것부터, 빈 제목은 「제목 없음」, 주소가 없으면 링크도 없다
    let on = row_list(section(&v, "rondo-on"));
    let titles: Vec<&str> = on.iter().map(|r| r["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["가게 메뉴판 다듬기", "제목 없음"]);
    assert_eq!(on[1]["href"], Value::Null);
    assert_eq!(on[1]["meta"], json!(["orchard", "12:00"]));
    // 끝남: PR 번호, https 가 아닌 주소는 링크로 만들지 않는다
    let done = row_list(section(&v, "rondo-done"));
    assert_eq!(done[0]["meta"], json!(["garden", "13:10", "PR 32"]));
    assert_eq!(done[0]["kind"], "task_done");
    assert_eq!(done[1]["title"], "주소 고르기 고침");
    assert_eq!(done[1]["href"], Value::Null);
    assert_eq!(done[1]["meta"], json!(["garden", "어제"]));
    // 머리 카드의 작업 목록 칸
    let head = &blocks(&v)[0];
    assert!(fields(head).contains(&pair("작업 목록", "5개, 나를 기다림 1개 | 14:30에 읽음")), "{head}");
    assert_eq!(board_reads(&seen).last().map(String::as_str), Some("/rondo/board"), ".json 은 읽어 둔 것만");

    // HTML: 사람이 열면 먼저 물어 본다. 같은 창 링크, 받은 javascript 주소는 없다, 다 읽었으니 다시 읽지 않는다
    let h = html(s.served, "/modules/rondo");
    assert_eq!(board_reads(&seen).last().map(String::as_str), Some("/rondo/board?fresh=1"));
    assert!(h.contains("<h2 id=\"h-rondo-me\">나를 기다림</h2>"), "{h}");
    assert!(h.contains("<h2 id=\"h-rondo-on\">하는 중</h2>"), "{h}");
    assert!(h.contains("<h2 id=\"h-rondo-done\">끝남</h2>"), "{h}");
    assert!(h.contains(&format!("<a class=\"t\" href=\"{ROOM}/#job-1f0c\">키로 쓰는 앱 첫 화면</a>")), "{h}");
    assert!(!h.contains("javascript:"), "{h}");
    assert!(!h.contains("hx-trigger=\"every"), "{h}");
    assert!(h.contains(&format!("<a class=\"tab fold\" {RONDO_TAB} aria-current=\"page\">")), "{h}");
    let md = request(s.served, "GET", "/modules/rondo.md", None, &served_headers()).text();
    assert!(md.contains("## 나를 기다림"), "{md}");
    assert!(md.contains("키로 쓰는 앱 첫 화면"), "{md}");

    // 끝남은 최근 다섯만, 나머지는 수만
    let mut many = board_example();
    let jobs = many["jobs"].as_array_mut().unwrap();
    for i in 0..6 {
        jobs.push(json!({"group": "done", "title": format!("끝난 일 {i}"), "repo": "garden", "at": format!("2026-12-28T0{i}:00:00Z"),
                         "job": format!("garden/done-{i}"), "state": null, "step": null, "url": null, "pr": null}));
    }
    set_board(&api, json!({"answer": many, "read_at": "2026-12-28T05:30:00Z"}));
    let v = page(s.served, "/modules/rondo.json");
    let done = section(&v, "rondo-done");
    assert_eq!(row_list(done).len(), 5);
    assert_eq!(done["more"], 3);
    assert_eq!(row_list(done)[0]["title"], "끝난 일 5");
}

#[test]
fn rondo_page_says_why_the_list_could_not_be_read() {
    let (api, _, _) = fake_api_calls(200);
    let s = site(&api.url(), "");
    post(s.served, "/modules/rondo", "on=1", &served_form());
    let note = |v: &Value, code: &str| -> String {
        blocks(v).iter().find(|b| b["code"] == code).unwrap_or_else(|| panic!("{code} 없음: {v}"))["text"].as_str().unwrap().to_owned()
    };
    // 맥이 폴더를 막음(503): 마지막 목록은 그대로, 메뉴 칸은 경고 그림
    let last = json!({"answer": board_example(), "read_at": "2026-12-28T05:30:00Z"});
    let mut b = last.clone();
    b["error"] = json!("folder_blocked");
    b["status"] = json!(503);
    set_board(&api, b);
    let v = page(s.served, "/modules/rondo.json");
    assert_eq!(codes(&v), ["rondo_board_failed"]);
    assert_eq!(
        note(&v, "rondo_board_failed"),
        "맥이 폴더를 막아 작업실이 읽지 못합니다. 아래는 마지막으로 읽은 목록입니다(읽은 때 14:30)."
    );
    assert_eq!(row_list(section(&v, "rondo-me")).len(), 1);
    assert!(fields(&blocks(&v)[0]).contains(&pair("작업 목록", "5개, 나를 기다림 1개 | 14:30에 읽음")), "머리는 까닭을 되풀이하지 않는다");
    assert!(
        fields(&card(&page(s.served, "/modules.json"), "rondo")).contains(&pair("작업 목록", "맥이 폴더를 막아 작업실이 읽지 못합니다"))
    );
    let h = html(s.served, "/now");
    assert!(h.contains(&format!("<a class=\"tab wn fold\" {RONDO_TAB}>")), "{h}");
    // 주소를 막음(403): 상태 코드를 같이 보인다
    let mut b = last.clone();
    b["error"] = json!("bad_host");
    b["status"] = json!(403);
    set_board(&api, b);
    let v = page(s.served, "/modules/rondo.json");
    assert!(note(&v, "rondo_board_failed").starts_with("작업실에 닿지 않습니다(상태 403)."), "{v}");
    // 약속과 다른 답: 어긋난 칸
    let b = json!({"read_at": null, "error": "bad_data", "status": 200, "detail": "jobs.0.title 80자까지"});
    set_board(&api, b);
    let v = page(s.served, "/modules/rondo.json");
    assert_eq!(note(&v, "rondo_board_failed"), "작업실 답이 약속과 달라 받지 않았습니다(jobs.0.title 80자까지).");
    assert!(blocks(&v).iter().all(|b| b["section"] != "rondo-me"), "받은 목록이 없으면 구역도 없다");
    // 읽는 중이면 잠시 뒤 다시 읽는다
    set_board(&api, json!({"reading": true}));
    let v = page(s.served, "/modules/rondo.json");
    assert_eq!(codes(&v), ["rondo_board_reading"]);
    assert!(html(s.served, "/modules/rondo").contains("hx-trigger=\"every 5s\""));
    // 설정에 작업실 주소가 없음
    set_board(&api, json!({"ready": false}));
    let v = page(s.served, "/modules/rondo.json");
    assert_eq!(codes(&v), ["rondo_board_unset"]);
    // 끄면 목록도 알림도 없다
    post(s.served, "/modules/rondo", "on=0", &served_form());
    let v = page(s.served, "/modules/rondo.json");
    assert_eq!(codes(&v), ["link_off"]);
}
