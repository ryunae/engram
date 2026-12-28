//! 할 일 다 보기(`/tasks`)와 항목 화면의 할 일 손보기: 날짜 없는 할 일 다 보기, 끝낸 일 다시 열기, 태그 고치기, 휴지통과 되살리기,
//! 앞일과 사람·장소 연결과 떼기. 사람은 serve 문의 사람 기기(phone), 봇은 토큰으로 보낸다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

fn post(port: u16, path: &str, body: &str, headers: &[(&str, &str)]) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), headers)
}

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn sent(calls: &Calls, method: &str, path: &str) -> Vec<(Option<String>, Value)> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == method && p.split('?').next() == Some(path))
        .map(|(_, _, a, b)| (a.clone(), b.clone()))
        .collect()
}

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

/// `.json` 의 구역 하나.
fn section<'a>(v: &'a Value, name: &str) -> &'a Value {
    v["blocks"].as_array().unwrap().iter().find(|b| b["section"] == name).unwrap_or_else(|| panic!("구역 {name} 없음: {v}"))
}

/// 구역의 줄 번호(차례대로).
fn ids(sec: &Value) -> Vec<String> {
    sec["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["rows"].as_array().unwrap())
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect()
}

fn item_json(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    r.json()["blocks"][0].clone()
}

/// 항목의 자세히 칸 한 줄.
fn plan_line<'a>(it: &'a Value, key: &str) -> &'a Value {
    it["plan"].as_array().unwrap().iter().find(|p| p["key"] == key).unwrap_or_else(|| panic!("자세히 {key} 없음: {it}"))
}

fn titles(line: &Value) -> Vec<String> {
    line["links"].as_array().unwrap().iter().map(|l| l["title"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn tasks_page_shows_every_open_task() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let html = get(s.served, "/tasks");
    let md = get(s.served, "/tasks.md");
    let js = get(s.served, "/tasks.json");
    assert_eq!((html.status, md.status, js.status), (200, 200, 200), "{}", html.text());
    let (html, md, v) = (html.text(), md.text(), js.json());
    // 구역 차례와 들어갈 줄: 밀린 일, 오늘(막힌 일 먼저), 날짜 있는 할 일(날마다), 날짜 없는 할 일(다), 오늘 끝낸 일
    let names: Vec<&str> = v["blocks"].as_array().unwrap().iter().filter_map(|b| b["section"].as_str()).collect();
    assert_eq!(names, ["tasks-late", "tasks-today", "tasks-ahead", "tasks-undated", "tasks-done"]);
    assert_eq!(ids(section(&v, "tasks-late")), ["202"]);
    assert_eq!(ids(section(&v, "tasks-today")), ["203", "201"]);
    let ahead = section(&v, "tasks-ahead");
    assert_eq!(ids(ahead), ["221"]);
    assert_eq!(ahead["groups"][0]["label"], "12월 30일 수요일");
    let undated = section(&v, "tasks-undated");
    assert_eq!(ids(undated), ["231", "232", "233", "234", "235", "236", "237"], "지금 선이 숨기는 두 개까지 다");
    assert_eq!(undated["more"], 0);
    let done = section(&v, "tasks-done");
    assert_eq!(ids(done), ["101", "102"]);
    // 줄 동작은 이 화면으로 돌아온다. 끝낸 일은 다시 열기
    let acts = |sec: &Value, i: usize| sec["groups"][0]["rows"][i]["actions"].clone();
    assert_eq!(acts(done, 0)[0]["name"], "task_reopen");
    assert_eq!(acts(done, 0)[0]["path"], "/tasks/101/reopen");
    assert_eq!(acts(done, 0)[0]["fields"]["back"], "/tasks");
    assert_eq!(acts(undated, 6)[0]["fields"]["back"], "/tasks");
    // 세 형식이 같은 줄을 말한다
    for id in ["202", "203", "201", "221", "237", "101", "102"] {
        assert!(html.contains(&format!("data-id=\"{id}\"")), "HTML 에 {id} 없음");
        assert!(md.contains(&format!("#{id}")), ".md 에 {id} 없음");
    }
    assert!(html.contains("data-section=\"tasks-undated\""), "{html}");
    assert!(html.contains("rel=\"alternate\" type=\"text/markdown\" href=\"/tasks.md\""));
    // 날짜 없는 할 일 하나를 열 수 있다(지금 선에서는 안 보이던 것)
    assert!(html.contains("href=\"/items/237\""), "{html}");
    assert_eq!(get(s.served, "/items/237").status, 200);
}

#[test]
fn now_more_opens_the_task_list() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let v = request(s.local, "GET", "/now.json", None, &[]).json();
    let ahead = section(&v, "ahead");
    assert_eq!((ahead["more"].as_i64(), ahead["more_href"].as_str()), (Some(2), Some("/tasks#tasks-undated")));
    let html = get(s.served, "/now").text();
    assert!(html.contains("href=\"/tasks#tasks-undated\""), "{html}");
    assert!(html.contains("2개 더"), "{html}");
    let md = request(s.local, "GET", "/now.md", None, &[]).text();
    assert!(md.contains("[2개 더](/tasks#tasks-undated)"), "{md}");
}

#[test]
fn reopen_a_task_finished_yesterday() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    // 항목 화면: 끝낸 일에는 끝내기 대신 다시 열기
    let it = item_json(s.served, "/items/111");
    let names: Vec<&str> = it["actions"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["task_reopen"]);
    assert_eq!(it["actions"][0]["fields"], json!({"v": "2", "back": "/items/111"}));
    let r = post(s.served, "/tasks/111/reopen", "v=2&back=%2Fitems%2F111", &form);
    assert_eq!(location(&r), "/items/111?did=reopened&item=111");
    let (auth, body) = sent(&calls, "PUT", "/item").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    assert_eq!(body, json!({"id": 111, "expected_version": 2, "changes": {"status": "todo"}, "said_by": "user", "actor": "user"}));
    let html = get(s.served, "/items/111?did=reopened&item=111").text();
    assert!(html.contains("data-code=\"reopened\"") && html.contains("다시 열었습니다"), "{html}");
    assert!(html.contains("data-action=\"task_done\""), "다시 연 일은 끝내기 단추: {html}");
    // 열린 일을 또 열면 거절(두 번 누름), 판이 낡아도 거절
    assert_eq!(location(&post(s.served, "/tasks/111/reopen", "back=%2Fitems%2F111", &form)), "/items/111?say=not_closed");
    let n = sent(&calls, "PUT", "/item").len();
    assert_eq!(location(&post(s.served, "/tasks/101/reopen", "v=1&back=%2Ftasks", &form)), "/tasks?say=version_conflict");
    assert_eq!(sent(&calls, "PUT", "/item").len(), n);
    // 할 일 다 보기에서 다시 열면 그 화면으로 돌아온다. 모르는 돌아갈 곳은 지금 화면
    assert_eq!(location(&post(s.served, "/tasks/101/reopen", "v=2&back=%2Ftasks", &form)), "/tasks?did=reopened&item=101");
    let html = get(s.served, "/tasks?did=reopened&item=101").text();
    assert!(html.contains("data-code=\"reopened\""), "{html}");
    assert_eq!(
        location(&post(s.served, "/tasks/202/done", "back=https%3A%2F%2Fevil.example%2F", &form)),
        "/now?did=done&item=202&change=202-3"
    );
    // 그만둔 일도 다시 연다. 봇도 쓸 수 있다
    assert_eq!(location(&post(s.served, "/tasks/203/drop", "", &form)), "/now?did=dropped&item=203&change=203-3");
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = post(s.local, "/tasks/203/reopen", "", &[("Authorization", bot.as_str()), ("Accept", "application/json")]);
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["item"]["status"], "todo");
    assert_eq!(sent(&calls, "PUT", "/item").pop().unwrap().1["said_by"], "bot");
    // 노트는 할 일이 아니다
    assert_eq!(location(&post(s.served, "/tasks/301/reopen", "", &form)), "/now?say=not_task");
}

#[test]
fn change_tags_and_send_a_note_to_the_trash() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    // 고치기 양식에 태그 칸(띄어쓰기로 이은 글)
    let html = get(s.served, "/items/301?edit=1").text();
    assert!(html.contains("name=\"tags\" value=\"생각\""), "{html}");
    // 쉼표, 띄어쓰기, # 를 받아 같은 것은 하나로
    let r = post(s.served, "/items/301", &format!("v=1&title={}&tags={}", enc("아침 생각"), enc("생각, #여행 여행  정리")), &form);
    assert_eq!(location(&r), "/items/301?did=saved");
    assert_eq!(sent(&calls, "PUT", "/item").pop().unwrap().1["changes"], json!({"tags": ["생각", "여행", "정리"]}));
    // 비우면 모두 뗀다
    let r = post(s.served, "/items/301", &format!("v=2&title={}&tags=", enc("아침 생각")), &form);
    assert_eq!(location(&r), "/items/301?did=saved");
    assert_eq!(sent(&calls, "PUT", "/item").pop().unwrap().1["changes"], json!({"tags": []}));
    // 같은 태그면 보내지 않는다
    let n = sent(&calls, "PUT", "/item").len();
    assert_eq!(
        location(&post(s.served, "/items/301", &format!("v=3&title={}&tags=", enc("아침 생각")), &form)),
        "/items/301?did=unchanged"
    );
    assert_eq!(sent(&calls, "PUT", "/item").len(), n);
    // 너무 긴 태그, 너무 많은 태그는 거절하고 친 글을 지킨다
    let long = "가".repeat(41);
    let r = post(s.served, "/items/301", &format!("v=3&title={}&tags={}", enc("아침 생각"), enc(&long)), &form);
    assert_eq!(r.status, 422);
    let html = r.text();
    assert!(html.contains("data-code=\"tag_too_long\"") && html.contains(&long), "{html}");
    let many: Vec<String> = (0..21).map(|i| format!("t{i}")).collect();
    let r = post(s.served, "/items/301", &format!("v=3&title={}&tags={}", enc("아침 생각"), enc(&many.join(" "))), &form);
    assert_eq!((r.status, r.text().contains("data-code=\"too_many_tags\"")), (422, true));
    assert_eq!(sent(&calls, "PUT", "/item").len(), n);

    // 휴지통: 노트에는 휴지통 단추, 누르면 cancelled 로 숨기고 되살리기를 준다
    let it = item_json(s.served, "/items/301");
    assert_eq!(it["actions"][0]["name"], "item_trash");
    assert_eq!(it["actions"][0]["fields"], json!({"v": "3", "back": "/items/301"}));
    let r = post(s.served, "/items/301/trash", "v=3&back=%2Fitems%2F301", &form);
    assert_eq!(location(&r), "/items/301?did=trashed&item=301");
    assert_eq!(sent(&calls, "PUT", "/item").pop().unwrap().1["changes"], json!({"status": "cancelled"}));
    let html = get(s.served, "/items/301?did=trashed&item=301").text();
    assert!(html.contains("data-code=\"trashed\""), "{html}");
    assert!(html.contains("action=\"/items/301/restore\""), "알림에 되살리기: {html}");
    assert!(html.contains("name=\"v\" value=\"4\""), "되살리기는 휴지통에 보낸 뒤의 판: {html}");
    // 두 번 보내지 않고, 되살리면 active
    assert_eq!(location(&post(s.served, "/items/301/trash", "back=%2Fitems%2F301", &form)), "/items/301?say=in_trash");
    let r = post(s.served, "/items/301/restore", "v=4&back=%2Fitems%2F301", &form);
    assert_eq!(location(&r), "/items/301?did=restored&item=301");
    assert_eq!(sent(&calls, "PUT", "/item").pop().unwrap().1["changes"], json!({"status": "active"}));
    assert_eq!(location(&post(s.served, "/items/301/restore", "back=%2Fitems%2F301", &form)), "/items/301?say=not_in_trash");
    // 할 일은 휴지통이 아니라 그만두기다
    assert_eq!(location(&post(s.served, "/items/201/trash", "back=%2Fitems%2F201", &form)), "/items/201?say=not_trashable");
    // 휴지통은 사람만
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = post(s.local, "/items/301/trash", "", &[("Authorization", bot.as_str()), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")));
}

#[test]
fn link_a_prior_task_and_a_person_to_a_task() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    // 앞일 연결 양식: 안 끝난 할 일 가운데 자기와 이미 이은 것(202)을 뺀다
    let it = item_json(s.served, "/items/201?link=before");
    let f = &it["link_form"];
    assert_eq!((f["code"].as_str(), f["find"].as_str()), (Some("before"), Some("/items/201?link=before&q=")));
    let rows: Vec<&str> = f["rows"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert!(!rows.contains(&"201") && !rows.contains(&"202") && rows.contains(&"221") && rows.contains(&"237"), "{rows:?}");
    let pick = f["rows"].as_array().unwrap().iter().find(|r| r["id"] == "221").unwrap();
    assert_eq!(pick["actions"][0]["path"], "/items/201/links");
    assert_eq!(pick["actions"][0]["fields"], json!({"kind": "depends_on", "to": "221", "back": "/items/201"}));
    // 이름으로 좁힌다
    let f = item_json(s.served, &format!("/items/201?link=before&q={}", enc("자료")))["link_form"].clone();
    let rows: Vec<&str> = f["rows"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(rows, ["221"]);
    let html = get(s.served, "/items/201?link=before").text();
    assert!(html.contains("data-role=\"link-form\" data-code=\"before\""), "{html}");

    // 앞일 하나를 잇는다
    let r = post(s.served, "/items/201/links", "kind=depends_on&to=221&back=%2Fitems%2F201", &form);
    assert_eq!(location(&r), "/items/201?did=linked&item=201");
    let (auth, body) = sent(&calls, "POST", "/link").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    assert_eq!(body, json!({"from": 201, "to": 221, "kind": "depends_on", "actor": "user"}));
    let it = item_json(s.served, "/items/201");
    assert_eq!(titles(plan_line(&it, "before")), ["서류 챙기기", "자료 보내기"]);
    // 고리(203 이 이미 201 을 기다린다)와 자기 자신은 거절
    assert_eq!(
        location(&post(s.served, "/items/201/links", "kind=depends_on&to=203&back=%2Fitems%2F201", &form)),
        "/items/201?say=link_cycle"
    );
    assert_eq!(
        location(&post(s.served, "/items/201/links", "kind=depends_on&to=201&back=%2Fitems%2F201", &form)),
        "/items/201?say=link_self"
    );
    // 앞일은 할 일만
    assert_eq!(
        location(&post(s.served, "/items/401/links", "kind=depends_on&to=201&back=%2Fitems%2F401", &form)),
        "/items/401?say=not_linkable"
    );

    // 사람과 장소: 진행 중인 사람, 장소 목록에서 고른다
    let f = item_json(s.served, "/items/201?link=with")["link_form"].clone();
    let rows: Vec<(&str, &str)> =
        f["rows"].as_array().unwrap().iter().map(|r| (r["id"].as_str().unwrap(), r["meta"][0].as_str().unwrap())).collect();
    assert_eq!(rows, [("601", "사람"), ("603", "사람"), ("602", "장소"), ("604", "장소")]);
    let r = post(s.served, "/items/201/links", "kind=with&to=603&back=%2Fitems%2F201", &form);
    assert_eq!(location(&r), "/items/201?did=linked&item=201");
    let it = item_json(s.served, "/items/201");
    let with = plan_line(&it, "with");
    assert_eq!(titles(with), ["다른 사람"]);
    let remove = &with["links"][0]["remove"];
    assert_eq!(remove["name"], "link_remove");
    let path = remove["path"].as_str().unwrap().to_owned();
    // 이미 이은 사람은 목록에서 빠진다
    let f = item_json(s.served, "/items/201?link=with")["link_form"].clone();
    assert!(f["rows"].as_array().unwrap().iter().all(|r| r["id"] != "603"));
    let html = get(s.served, "/items/201?did=linked&item=201").text();
    assert!(html.contains("data-code=\"linked\"") && html.contains("다른 사람"), "{html}");

    // 떼기: 사람, 그리고 원래 있던 앞일(202)
    assert_eq!(location(&post(s.served, &path, "back=%2Fitems%2F201", &form)), "/items/201?did=unlinked&item=201");
    assert_eq!(location(&post(s.served, "/items/201/links/2020/remove", "back=%2Fitems%2F201", &form)), "/items/201?did=unlinked&item=201");
    assert_eq!(sent(&calls, "POST", "/link/remove").pop().unwrap().1, json!({"id": 2020, "actor": "user"}));
    let it = item_json(s.served, "/items/201");
    assert_eq!(titles(plan_line(&it, "before")), ["자료 보내기"]);
    assert!(titles(plan_line(&it, "with")).is_empty());
    // 다른 항목의 연결 번호로는 떼지 못하고, 뗀 것을 또 떼도 없다
    let n = sent(&calls, "POST", "/link/remove").len();
    assert_eq!(location(&post(s.served, "/items/202/links/2030/remove", "back=%2Fitems%2F202", &form)), "/items/202?say=link_gone");
    assert_eq!(location(&post(s.served, "/items/201/links/2020/remove", "back=%2Fitems%2F201", &form)), "/items/201?say=link_gone");
    assert_eq!(sent(&calls, "POST", "/link/remove").len(), n);
    // 봇도 잇는다(사람 이름표 없이)
    let bot = format!("Bearer {BOT_TOKEN}");
    let h = [("Authorization", bot.as_str()), ("Content-Type", "application/json"), ("Accept", "application/json")];
    let r = post(s.local, "/items/201/links", r#"{"kind": "with", "to": 604}"#, &h);
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(sent(&calls, "POST", "/link").pop().unwrap().1, json!({"from": 201, "to": 604, "kind": "with"}));
    // 꾸민 양식
    assert_eq!(location(&post(s.served, "/items/201/links", "kind=related&to=221&back=%2Fitems%2F201", &form)), "/items/201?say=bad_form");
}

/// 가짜 API 의 론도 줄 읽기(`GET /rondo/lines`, 물음표 뒤까지).
fn line_reads(seen: &Seen) -> Vec<String> {
    seen.lock().unwrap().iter().filter(|(p, _)| p.starts_with("/rondo/lines")).map(|(p, _)| p.clone()).collect()
}

#[test]
fn rondo_finished_jobs_join_the_task_list_only_while_on() {
    let (api, seen, _) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let owner = format!("Bearer {OWNER_TOKEN}");
    let body = json!({"answer": board_example(), "read_at": "2026-12-28T05:30:00Z", "lines": board_lines_example()}).to_string();
    let r = request(
        api.port,
        "POST",
        "/rondo/_board",
        Some(body.as_bytes()),
        &[("Authorization", owner.as_str()), ("Content-Type", "application/json")],
    );
    assert_eq!(r.status, 200);
    let has = |v: &Value| v["blocks"].as_array().unwrap().iter().any(|b| b["section"] == "tasks-rondo");
    // 꺼져 있으면 구역이 없다
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let v = request(s.served, "GET", "/tasks.json", None, &h).json();
    assert!(!has(&v), "{v}");
    // 켜면 맨 아래에 붙는다: 제목, 저장소, 끝난 때, PR 번호, PR 링크(새 창)
    post(s.served, "/modules/rondo", "on=1", &served_form());
    let v = request(s.served, "GET", "/tasks.json", None, &h).json();
    assert_eq!(line_reads(&seen).last().map(String::as_str), Some("/rondo/lines?limit=20"), ".json 은 읽어 둔 것만");
    let last = v["blocks"].as_array().unwrap().last().unwrap();
    assert_eq!((last["section"].as_str(), last["title"].as_str()), (Some("tasks-rondo"), Some("론도가 끝낸 일")));
    let rows = last["groups"][0]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["title"], "첫 화면 빨리 열기");
    assert_eq!(rows[0]["meta"], json!(["garden", "13:10", "PR 32"]));
    assert_eq!((rows[0]["href"].as_str(), rows[0]["away"].as_bool()), (Some("https://github.com/example/garden/pull/32"), Some(true)));
    assert!(rows[0]["actions"].as_array().unwrap().is_empty(), "엔그램 할 일이 아니라 다시 열기가 없다");
    assert_eq!(rows[1]["meta"], json!(["orchard", "12월 26일 토요일", "PR 7"]));
    // HTML: 사람이 열면 먼저 물어 본다. PR 은 새 창
    let html = get(s.served, "/tasks").text();
    assert_eq!(line_reads(&seen).last().map(String::as_str), Some("/rondo/lines?limit=20&fresh=1"));
    assert!(html.contains("<h2 id=\"h-tasks-rondo\">론도가 끝낸 일</h2>"), "{html}");
    assert!(
        html.contains(
            "<a class=\"t\" href=\"https://github.com/example/garden/pull/32\" target=\"_blank\" rel=\"noopener noreferrer\">첫 화면 빨리 열기</a>"
        ),
        "{html}"
    );
    // 봇은 부르지도 않고 보지도 못한다
    let n = line_reads(&seen).len();
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = request(s.local, "GET", "/tasks", None, &[("Authorization", bot.as_str()), ("Accept", "application/json")]);
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(!has(&r.json()));
    assert_eq!(line_reads(&seen).len(), n);
    // 끄면 다시 없다
    post(s.served, "/modules/rondo", "on=0", &served_form());
    let v = request(s.served, "GET", "/tasks.json", None, &h).json();
    assert!(!has(&v), "{v}");
    // 설정에 론도가 없으면 묻지 않는다
    let s2 = site(&api.url(), "[modules]\nenabled = [\"work\"]\n");
    let n = line_reads(&seen).len();
    let v = request(s2.served, "GET", "/tasks.json", None, &h).json();
    assert!(!has(&v));
    assert_eq!(line_reads(&seen).len(), n);
}
