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
    assert_eq!(codes(&v), ["links"]);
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
    // 리베레토: 받는 문이 없어 스위치 없이 준비 중
    let l = card(&v, "libretto");
    assert_eq!((l["state"].as_str(), l["state_text"].as_str(), l["door"].is_null()), (Some("soon"), Some("준비 중"), true));
    assert_eq!(fields(&l)[1], pair("받는 문", "아직 없음. 리베레토 프로젝트에서 정하는 중"));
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
    assert!(h.contains("data-role=\"module\" data-module=\"libretto\" data-state=\"soon\""), "{h}");
    assert_eq!(h.matches("data-role=\"switch\"").count(), 1, "{h}");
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
    assert!(md.contains("## 리베레토 | 준비 중"), "{md}");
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
    assert!(h.contains(&format!("<a class=\"tab\" {RONDO_TAB}>")), "{h}");
    assert!(h.contains("data-role=\"module-open\""), "{h}");
    let v = page(s.served, "/modules.json");
    let r = card(&v, "rondo");
    assert_eq!((r["state"].as_str(), r["in_menu"].as_bool()), (Some("on"), Some(true)));
    assert_eq!(r["door"]["at"], "13:15");
    assert_eq!(r["door"]["action"]["fields"], json!({"on": "0", "back": "/modules"}), "켜져 있으면 끄는 동작");
    assert_eq!(fields(&r)[..2], [pair("나가는 것", "론도 태그를 단 확정 기억 3개"), pair("들어오는 것", "론도 설계 뒤 정함")]);
    // 다른 화면에도 메뉴 칸이 생긴다
    let h = html(s.served, "/now");
    assert!(h.contains(&format!("<a class=\"tab\" {RONDO_TAB}>")), "{h}");
    let h = html(s.served, "/bots");
    assert!(h.contains(RONDO_TAB), "{h}");

    // 모듈 화면: 머리(연결 설정으로), 론도가 정할 자리, 론도가 읽는 기억
    let v = page(s.served, "/modules/rondo.json");
    let head = &blocks(&v)[0];
    assert_eq!((head["role"].as_str(), head["state"].as_str()), (Some("module"), Some("on")));
    assert_eq!(codes(&v), ["module_slot"]);
    let mems = blocks(&v).iter().find(|b| b["section"] == "rondo-memories").unwrap();
    let list = mems["groups"][0]["rows"].as_array().unwrap();
    let rows: Vec<(&str, &str)> = list.iter().map(|r| (r["id"].as_str().unwrap(), r["href"].as_str().unwrap())).collect();
    assert_eq!(rows, [("502", "/items/502"), ("501", "/items/501")]);
    assert_eq!(list[1]["meta"], json!(["결정"]), "론도, 지식 태그는 빼고 보인다");
    let h = html(s.served, "/modules/rondo");
    assert!(h.contains("<h1>론도</h1>"), "{h}");
    assert!(h.contains("data-role=\"link-settings\""), "{h}");
    assert!(h.contains(&format!("<a class=\"tab\" {RONDO_TAB} aria-current=\"page\">")), "{h}");
    assert!(!h.contains("role=\"switch\""), "모듈 화면에서는 켜고 끄지 않는다(연결 설정으로)");
    assert!(h.contains("data-code=\"module_slot\""), "{h}");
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
    let r = post(s.served, "/modules/libretto", "on=1", &served_form());
    assert_eq!(location(&r), "/modules?say=not_door&module=libretto");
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
    assert!(h.contains(&format!("<a class=\"tab wn\" {RONDO_TAB}>")), "{h}");
    assert!(h.contains("<span class=\"vh\">, 연결 전</span>"), "{h}");
    // 모듈 화면: 무엇이 빠졌고 어떻게 만드는지
    let v = page(s.served, "/modules/rondo.json");
    assert_eq!(codes(&v), ["link_waiting", "module_slot"]);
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
fn libretto_is_coming_soon_without_a_switch() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let v = page(s.served, "/modules/libretto.json");
    assert_eq!((blocks(&v)[0]["state"].as_str(), blocks(&v)[0]["door"].is_null()), (Some("soon"), true));
    assert_eq!(codes(&v), ["module_soon"]);
    let h = html(s.served, "/modules/libretto");
    assert!(h.contains("<h1>리베레토</h1>"), "{h}");
    assert!(!h.contains("role=\"switch\""), "{h}");
    assert!(!h.contains("data-module=\"libretto\" aria-current"), "준비 중인 모듈은 메뉴 칸이 없다");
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
