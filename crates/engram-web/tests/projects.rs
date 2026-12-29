//! 프로젝트(옛 화면 「분류」 `/projects` 와 프로젝트 페이지 `/project/N` 에서 옮김, 2026-12-29): 목록(칩 프로젝트, 거래처, 저장소,
//! 큰 별로 묶음, 검토할 프로젝트, 보류와 완료 접기), 프로젝트 화면(머리, 붙은 별, 정보 칸, 할 일 쪽과 기록 쪽), 만들기, 고치기,
//! 작업일지, 단계 바꾸기, 검토 카드의 계속, 별 판의 「프로젝트」 구역. 지우기는 없다. 프로젝트는 지어낸 것이다.

mod common;

use common::projects::*;
use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn get_json(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    r.json()
}

/// 칸 하나(구역이면 그 구역 이름).
fn block(doc: &Value, role: &str) -> Value {
    doc["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["role"] == role || (b["role"] == "section" && b["section"] == role))
        .cloned()
        .unwrap_or_else(|| panic!("{role} 칸 없음"))
}

fn post(port: u16, path: &str, body: &str) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), &served_form())
}

fn location(r: &Resp) -> String {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap().to_owned()
}

fn sent(calls: &Calls, method: &str, path: &str) -> Vec<Value> {
    calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == method && p == path).map(|(_, _, _, b)| b.clone()).collect()
}

fn titles(rows: &Value) -> Vec<String> {
    rows.as_array().unwrap().iter().map(|r| r["title"].as_str().unwrap().to_owned()).collect()
}

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
}

#[test]
fn list_groups_live_projects_by_star() {
    let (api, _, _) = projects_api();
    let s = site(&api.url(), "");
    let v = block(&get_json(s.served, "/projects.json"), "projects");
    assert_eq!(v["kind"], "project");
    // 진행 중(계획중 포함) 넷: 고정한 큰 별(글쓰기) 먼저, 다음은 이름 차례, 별 없는 것은 맨 뒤. 인박스와 원고는 없다
    let groups: Vec<(Value, Vec<String>)> =
        v["groups"].as_array().unwrap().iter().map(|g| (g["label"].clone(), titles(&g["rows"]))).collect();
    assert_eq!(
        groups,
        [
            (json!("글쓰기"), vec![MAIN_NAME.to_owned()]),
            (json!("요리 연습"), vec![QUIET.to_owned(), LATE.to_owned()]),
            (json!("별 없음"), vec![QUIET2.to_owned()])
        ]
    );
    assert_eq!(v["live"], 4);
    // 줄: 작은 별, 남은 일, 막힘, 마감. 막혔거나 마감이 지난 것만 표시
    let rows: Vec<&Value> = v["groups"].as_array().unwrap().iter().flat_map(|g| g["rows"].as_array().unwrap()).collect();
    assert_eq!(rows[0]["meta"], json!(["남은 일 3", "막힘 1", "마감 12월 31일"]));
    assert_eq!(rows[0]["flagged"], true);
    assert_eq!(rows[0]["href"], "/projects/5801");
    assert_eq!(rows[1]["meta"], json!(["식단 기록"]));
    assert_eq!(rows[2]["meta"], json!(["마감 12월 20일", "8일 지남"]));
    assert_eq!(rows[2]["flagged"], true);
    // 검토할 프로젝트: 14일 넘게 사람 기록이 없는 것, 오래된 것부터. 계속(주 단추, 열쇠), 보류, 완료
    assert_eq!(titles(&v["review"]), [QUIET, QUIET2]);
    assert_eq!(v["review"][0]["meta"], json!(["식단 기록", "27일째 기록 없음"]));
    let acts: Vec<&str> = v["review"][0]["actions"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect();
    assert_eq!(acts, ["project_keep", "project_stage", "project_stage"]);
    assert_eq!(v["review"][0]["actions"][1]["fields"], json!({"to": "hold", "back": "/projects"}));
    assert!(v["review"][0]["actions"][0]["fields"]["key"].as_str().is_some_and(|k| k.len() == 32));
    // 접은 것: 보류(다시 진행), 완료와 보관
    assert_eq!(titles(&v["paused"]), [PAUSED]);
    assert_eq!(v["paused"][0]["actions"][0]["fields"], json!({"to": "resume", "back": "/projects"}));
    assert_eq!(titles(&v["ended"]), [ENDED]);
    assert_eq!(v["new"]["path"], "/projects");
    assert_eq!(v["new"]["fields"]["subkind"], "project");

    // 거래처, 저장소 칩
    let c = block(&get_json(s.served, "/projects.json?kind=client"), "projects");
    assert_eq!(c["groups"][0]["label"], "요리 연습");
    assert_eq!(titles(&c["groups"][0]["rows"]), [CLIENT]);
    assert_eq!(c["review"], json!([]));
    assert_eq!(c["chips"].as_array().unwrap().iter().filter(|x| x["here"] == true).count(), 1);
    assert_eq!(c["chips"][1]["href"], "/projects?kind=client");
    let r = block(&get_json(s.served, "/projects.json?kind=repo"), "projects");
    assert_eq!(titles(&r["groups"][0]["rows"]), [REPO]);
    assert_eq!(get(s.served, "/projects?kind=person").status, 404);

    // HTML: 머리, 칩, 만들기 줄, 묶음 이름(h3), 접기. 넓은 화면은 오른쪽에 맨 위 프로젝트를 연다
    let html = get(s.served, "/projects").text();
    assert!(html.contains("data-role=\"project-kinds\""), "{html}");
    assert!(html.contains("data-role=\"project-new\"") && html.contains("placeholder=\"새 프로젝트 이름\""), "{html}");
    assert!(html.contains("<h3 data-role=\"group\">글쓰기</h3>") && html.contains("<h3 data-role=\"group\">별 없음</h3>"), "{html}");
    assert!(html.contains("data-role=\"project-review\"") && html.contains("data-role=\"project-paused\""), "{html}");
    assert!(html.contains("data-role=\"project\" data-id=\"5801\""), "오른쪽 칸: {html}");
    assert!(!html.contains(BOOK) && !html.contains("(없음)"), "{html}");
    // 지우기는 없다
    assert!(!html.contains("/remove") && !html.contains("/delete"), "{html}");
    let md = get(s.served, "/projects.md").text();
    assert!(md.contains("### 글쓰기\n\n") && md.contains("### 검토할 프로젝트\n\n"), "{md}");
}

#[test]
fn project_page_shows_work_and_records() {
    let (api, _, _) = projects_api();
    let s = site(&api.url(), "");
    let v = block(&get_json(s.served, "/projects/5801.json"), "project");
    assert_eq!(v["name"], MAIN_NAME);
    assert_eq!(v["meta"], json!(["남은 일 3", "완료 1", "마지막 기록 어제"]));
    assert_eq!(v["stars"], json!([{"name": "글쓰기", "href": engram_web::views::stars::href("글쓰기", None)}]));
    let facts: Vec<(String, String)> = v["facts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["label"].as_str().unwrap().to_owned(), f["value"].as_str().unwrap().to_owned()))
        .collect();
    assert_eq!(
        facts,
        [
            ("상태", "진행중"),
            ("마감", "12월 31일, 3일 남음"),
            ("별칭", "새 화면"),
            ("저장소", REPO),
            ("요약", "옛 화면 기능을 새 화면으로 옮긴다")
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
    let secs: Vec<(String, Vec<String>)> = v["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x["section"].as_str().unwrap().to_owned(), titles(&x["groups"][0]["rows"])))
        .collect();
    let want: Vec<(&str, Vec<&str>)> = vec![
        // 막힌 일 먼저. 지난 일정과 지운 글은 없다
        ("project-tasks", vec!["답 기다리기", "목록 화면", "화면 그림"]),
        ("project-events", vec!["검토 회의"]),
        ("project-children", vec!["하위 일"]),
        ("project-notes", vec!["설계 메모"]),
        ("project-logs", vec!["첫 작업"]),
        ("project-said", vec!["언급한 노트"]),
    ];
    assert_eq!(
        secs,
        want.into_iter().map(|(a, b)| (a.to_owned(), b.into_iter().map(str::to_owned).collect::<Vec<_>>())).collect::<Vec<_>>()
    );
    // 할 일 줄은 끝내기와 그만두기, 뒤에 이 화면으로 온다
    let task = &v["sections"][0]["groups"][0]["rows"][1];
    assert_eq!(task["meta"], json!(["내일"]));
    assert_eq!(task["actions"][0]["fields"]["back"], "/projects/5801");
    assert_eq!(titles(&v["done"]), ["시안"]);
    assert_eq!(titles(&v["changes"]), ["상태, 마감", "만듦"]);
    assert_eq!(v["old"], "https://old.example:8769/project/5801");
    assert_eq!(v["edit"], Value::Null);

    let html = get(s.served, "/projects/5801").text();
    assert!(html.contains("<h1>새 화면 만들기</h1>"), "{html}");
    assert!(html.contains("data-role=\"project-cols\""), "두 줄기: {html}");
    assert!(html.contains("href=\"/projects/5801?edit=1\"") && html.contains("href=\"/projects/5801?log=1\""), "{html}");
    // 아래 입력 칸은 이 프로젝트에 넣는다
    assert!(html.contains("<input type=\"hidden\" name=\"project\" value=\"5801\">"), "{html}");
    assert!(html.contains("placeholder=\"이 프로젝트에 할 일 적기\""), "{html}");
    // 넓은 화면 왼쪽 칸은 같은 목록(이 줄을 고름)
    assert!(html.contains("data-role=\"projects\""), "{html}");
    let md = get(s.served, "/projects/5801.md").text();
    assert!(md.starts_with("# 새 화면 만들기 / 프로젝트\n\n남은 일 3 | 완료 1 | 마지막 기록 어제\n\n"), "{md}");
    assert!(md.contains("### 끝낸 일\n\n"), "{md}");

    // 별은 별 판으로, 사람은 옛 화면으로, 없는 것은 404
    let r = get(s.served, "/projects/711");
    assert_eq!(r.status, 303, "{}", r.text());
    assert_eq!(r.header("Location").unwrap(), engram_web::views::stars::href("식단 기록", Some("요리 연습")));
    let r = get(s.served, "/projects/901");
    assert_eq!(r.header("Location").unwrap(), "https://old.example:8769/project/901");
    assert_eq!(get(s.served, "/projects/999").status, 404);
    assert_eq!(get(s.served, "/projects/x").status, 404);
}

#[test]
fn new_project_goes_to_its_page_once() {
    let (api, _, calls) = projects_api();
    let s = site(&api.url(), "");
    let body = "key=0123456789abcdef0123456789abcdef&subkind=client&text=%EC%83%88+%EA%B1%B0%EB%9E%98%EC%B2%98";
    assert_eq!(location(&post(s.served, "/projects", body)), format!("/projects/{MADE}?did=project_made"));
    // 같은 양식을 두 번 보내도 한 번만 만든다
    assert_eq!(location(&post(s.served, "/projects", body)), format!("/projects/{MADE}?did=project_made"));
    let made = sent(&calls, "POST", "/project");
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(
        made[0],
        json!({"actor": "user", "source_key": "web:0123456789abcdef0123456789abcdef", "name": "새 거래처", "subkind": "client"})
    );
    // 겹친 이름과 빈 이름은 그 종류 목록으로 알린다
    let taken = format!("key=1123456789abcdef0123456789abcdef&subkind=project&text={}", enc(MAIN_NAME));
    assert_eq!(location(&post(s.served, "/projects", &taken)), "/projects?say=project_name_taken");
    assert_eq!(location(&post(s.served, "/projects", "subkind=repo&text=+")), "/projects?kind=repo&say=project_bad_name");
    let html = get(s.served, "/projects?say=project_name_taken").text();
    assert!(html.contains("data-code=\"project_name_taken\""), "{html}");
    // .json 은 결과를 바로 준다. 봇은 쓰지 못한다(사람만)
    let mut h: Vec<_> = served_form().into_iter().filter(|(k, _)| *k != "Accept").collect();
    h.push(("Accept", "application/json"));
    let r = request(s.served, "POST", "/projects", Some(b"subkind=project&name=%EB%98%90+%ED%95%98%EB%82%98"), &h);
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["href"], format!("/projects/{MADE}"));
    let bot = format!("Bearer {BOT_TOKEN}");
    for path in ["/projects", "/projects/5801", "/projects/5801/log", "/projects/5801/stage", "/projects/5801/keep"] {
        let r = request(
            s.local,
            "POST",
            path,
            Some(b"subkind=project&name=x&to=hold&text=x"),
            &[("Authorization", &bot), ("Accept", "application/json"), ("Content-Type", "application/x-www-form-urlencoded")],
        );
        assert_eq!(r.status, 403, "{path} {}", r.text());
    }
    // 만든 것, 겹친 이름, .json
    assert_eq!(sent(&calls, "POST", "/project").len(), 3);
}

#[test]
fn edit_sends_changed_fields_and_star_links() {
    let (api, _, calls) = projects_api();
    let s = site(&api.url(), "");
    let v = block(&get_json(s.served, "/projects/5801.json?edit=1"), "project");
    let e = &v["edit"];
    assert_eq!(e["action"]["path"], "/projects/5801");
    assert_eq!(e["action"]["fields"]["v"], "5");
    assert_eq!(e["statuses"], json!(["계획중", "진행중", "완료", "보류", "보관"]));
    assert_eq!((e["due"].as_str(), e["repos"].as_str()), (Some("2026-12-31"), Some(REPO)));
    assert_eq!(e["stars"], json!(["704"]));
    assert_eq!(e["summary"], "옛 화면 기능을 새 화면으로 옮긴다");
    let html = get(s.served, "/projects/5801?edit=1").text();
    assert!(html.contains("data-role=\"project-edit\""), "{html}");
    assert_eq!(html.matches("name=\"star\"").count(), 2, "붙은 별 하나와 더 붙일 칸: {html}");

    // 마감 지우기, 요약 바꾸기, 저장소 비우기, 아래 별 더 붙이기. 이름과 상태는 그대로라 보내지 않는다
    let form = format!(
        "v=5&name={}&status=%EC%A7%84%ED%96%89%EC%A4%91&due=&star=704&star={STAR_SUB}&repos=&summary=%EC%83%88+%EC%9A%94%EC%95%BD",
        enc(MAIN_NAME)
    );
    assert_eq!(location(&post(s.served, "/projects/5801", &form)), "/projects/5801?did=project_saved");
    let puts = sent(&calls, "PUT", "/item");
    assert_eq!(puts.len(), 1);
    assert_eq!(puts[0]["expected_version"], 5);
    assert_eq!(puts[0]["changes"], json!({"day": null, "body": "새 요약", "props": {}}));
    assert_eq!(sent(&calls, "POST", "/link"), [json!({"actor": "user", "from": MAIN, "to": STAR_SUB, "kind": "area"})]);
    // 같은 양식(옛 판)을 다시 보내면 첫째의 답(두 번 누름)
    assert_eq!(location(&post(s.served, "/projects/5801", &form)), "/projects/5801?did=project_saved");
    assert_eq!(sent(&calls, "PUT", "/item").len(), 1);

    // 별을 모두 떼기(판 6)
    let off =
        format!("v=6&name={}&status=%EC%A7%84%ED%96%89%EC%A4%91&due=&star=&repos=&summary=%EC%83%88+%EC%9A%94%EC%95%BD", enc(MAIN_NAME));
    assert_eq!(location(&post(s.served, "/projects/5801", &off)), "/projects/5801?did=project_saved");
    let removed: Vec<Value> = sent(&calls, "POST", "/link/remove").iter().map(|b| b["id"].clone()).collect();
    assert_eq!(removed, [json!(LINK), json!(9101)]);
    // 바뀐 것이 없으면, 옛 판이면, 마감이 날짜가 아니면, 저장소 모양이 틀리면 고치기를 다시 연다
    let same = off.replace("&star=", "");
    assert_eq!(location(&post(s.served, "/projects/5801", &same)), "/projects/5801?edit=1&say=project_same");
    let stale = off.replace("v=6", "v=4");
    assert_eq!(location(&post(s.served, "/projects/5801", &stale)), "/projects/5801?edit=1&say=version_conflict");
    let bad_due = off.replace("due=", "due=12%EC%9B%94");
    assert_eq!(location(&post(s.served, "/projects/5801", &bad_due)), "/projects/5801?edit=1&say=project_bad_due");
    let bad_repo = off.replace("repos=", "repos=only");
    assert_eq!(location(&post(s.served, "/projects/5801", &bad_repo)), "/projects/5801?edit=1&say=project_bad_repos");
    let bad_status = off.replace("status=%EC%A7%84%ED%96%89%EC%A4%91", "status=x");
    assert_eq!(location(&post(s.served, "/projects/5801", &bad_status)), "/projects/5801?edit=1&say=project_bad");
    let html = get(s.served, "/projects/5801?edit=1&say=project_bad_due").text();
    assert!(html.contains("data-code=\"project_bad_due\""), "{html}");
}

#[test]
fn log_keep_and_stage() {
    let (api, _, calls) = projects_api();
    let s = site(&api.url(), "");
    let v = block(&get_json(s.served, "/projects/5801.json?log=1"), "project");
    assert_eq!(v["log"]["path"], "/projects/5801/log");
    let html = get(s.served, "/projects/5801?log=1").text();
    assert!(html.contains("data-role=\"project-log\"") && html.contains("maxlength=\"10000\""), "{html}");

    let body = "key=2123456789abcdef0123456789abcdef&text=%EC%B2%AB+%EC%A4%84%0D%0A%EB%91%98%EC%A7%B8+%EC%A4%84";
    assert_eq!(location(&post(s.served, "/projects/5801/log", body)), "/projects/5801?did=project_logged");
    let caps = sent(&calls, "POST", "/capture");
    assert_eq!(caps.len(), 1);
    assert_eq!(caps[0]["source_key"], "web:2123456789abcdef0123456789abcdef");
    assert_eq!(caps[0]["text"], "첫 줄\n둘째 줄");
    assert_eq!(caps[0]["items"], json!([{"kind": "log", "title": "첫 줄", "body": "둘째 줄", "tags": ["작업일지"], "project_id": MAIN}]));
    assert_eq!(location(&post(s.served, "/projects/5801/log", "text=+")), "/projects/5801?log=1&say=project_empty_log");

    // 검토 카드의 계속: 작업일지 한 줄, 온 곳(목록)으로
    let keep = "key=3123456789abcdef0123456789abcdef&back=%2Fprojects";
    assert_eq!(location(&post(s.served, "/projects/5801/keep", keep)), "/projects?did=project_kept");
    let caps = sent(&calls, "POST", "/capture");
    assert_eq!(caps[1]["items"], json!([{"kind": "log", "title": "검토: 계속 진행", "tags": ["작업일지"], "project_id": MAIN}]));

    // 단계 바꾸기: 보류(틀 없음 = 단계 이름), 돌아갈 곳은 정해 둔 것만
    assert_eq!(
        location(&post(s.served, "/projects/5801/stage", "to=hold&back=%2Fprojects%3Fkind%3Dclient")),
        "/projects?kind=client&did=project_held"
    );
    let puts = sent(&calls, "PUT", "/item");
    assert_eq!(puts[0]["changes"], json!({"status": "보류"}));
    assert_eq!(
        location(&post(s.served, "/projects/5801/stage", "to=resume&back=https%3A%2F%2Fevil.example")),
        "/projects?did=project_resumed"
    );
    assert_eq!(sent(&calls, "PUT", "/item")[1]["changes"], json!({"status": "진행중"}));
    assert_eq!(location(&post(s.served, "/projects/5801/stage", "to=x")), "/projects?say=project_bad");
    assert_eq!(location(&post(s.served, "/projects/901/stage", "to=hold")), "/projects?say=project_gone");
}

#[test]
fn capture_bar_on_project_page_adds_to_the_project() {
    let (api, _, calls) = projects_api();
    let s = site(&api.url(), "");
    let body = "key=4123456789abcdef0123456789abcdef&project=5801&text=%EC%83%88+%EC%9D%BC";
    let to = location(&post(s.served, "/items", body));
    assert_eq!(to, "/projects/5801?did=added&item=4700");
    let caps = sent(&calls, "POST", "/capture");
    assert_eq!(caps[0]["items"][0]["project_id"], MAIN);
    assert_eq!(caps[0]["items"][0]["kind"], "task");
}

#[test]
fn star_board_lists_its_projects() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    // 큰 별: 바로 붙은 것과 아래 별 것(작은 별 이름). 거래처는 종류를 적는다. 보류와 완료는 없다
    let doc = get_json(s.served, &format!("{}.json", engram_web::views::stars::href("요리 연습", None)));
    let sec = block(&doc, "star-projects");
    assert_eq!(titles(&sec["groups"][0]["rows"]), [QUIET, LATE, CLIENT]);
    assert_eq!(sec["groups"][0]["rows"][0]["meta"], json!(["식단 기록"]));
    assert_eq!(sec["groups"][0]["rows"][2]["meta"], json!(["거래처", "식단 기록"]));
    // 아래 별: 그 별에 붙은 것만
    let doc = get_json(s.served, &format!("{}.json", engram_web::views::stars::href("식단 기록", Some("요리 연습"))));
    assert_eq!(titles(&block(&doc, "star-projects")["groups"][0]["rows"]), [QUIET, CLIENT]);
    // 지도 칩에 프로젝트 목록
    let html = get(s.served, "/about").text();
    assert!(html.contains("href=\"/projects\""), "{html}");
}
