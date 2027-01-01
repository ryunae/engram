//! 캔버스 화면(/canvas, /canvas/<id>, /canvas.json). 가짜 API 를 쓴다.
//!
//! Chrome 으로 끌어 보는 시험은 `browser_canvas_page.rs` 에 있다.
//! 그 시험에 넘기던 HTML, CSP, 판 자료는 `common::pages::canvas_fixture` 가 만든다.

mod common;

use std::collections::BTreeSet;

use common::Calls;
use common::pages::*;
use common::with;
use engram_testkit::{Value, json};

/// `pages.CANVAS_CSS`: 실행 파일의 상수.
fn canvas_css() -> String {
    Calls::new().ok("pages.const", json!(["CANVAS_CSS"])).as_str().unwrap().to_owned()
}

/// `pages.nav_icon("/canvas")`. 기대값은 `NAV_ICONS` 의 이름이다.
fn canvas_nav() -> String {
    format!(r#"<a href="/canvas" class="on" aria-current="page">{}캔버스</a>"#, icon("layout-grid"))
}

fn ids(v: &Value) -> Vec<i64> {
    v.as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect()
}

#[test]
fn test_lists_what_can_be_opened() {
    let site = Site::start(canvas_routes());
    let (code, body) = site.get("/canvas");
    assert_eq!(code, 200);
    assert_in(&body, "<h1>캔버스</h1>");
    assert_in_order(&body, &[r#"href="/canvas/20""#, r#"href="/canvas/10""#, r#"href="/canvas/11""#, r#"href="/canvas/71""#]);
    assert_not_in(&body, r#"href="/canvas/72""#); // 저장소(개발) 프로젝트는 캔버스에 없다
    assert_in(&body, "남은 일 2");
    assert_not_in(&body, r#"href="/canvas/None""#);
    assert_not_in(&body, r#"id="cvdata""#);
}

#[test]
fn test_clients_and_repos_are_folded_with_busy_ones_first() {
    let body = Site::start(canvas_routes()).get("/canvas").1;
    assert_in(&body, "<details");
    assert_in_order(&body, &[r#"href="/canvas/71""#, r#"href="/canvas/74""#]);
}

#[test]
fn test_areas_and_projects_are_tiles_with_a_share_bar() {
    let body = Site::start(canvas_routes()).get("/canvas").1;
    // 남은 일 2, 완료 1: 완료가 먼저 서고 남은 일이 그 뒤를 잇는다
    assert_in(&body, r#"<a class="maptile" href="/canvas/10"><b>시험 스튜디오</b>"#);
    assert_in(&body, r#"<rect class="d" x="0" width="33" height="4"/><rect class="o" x="33" width="66" height="4"/>"#);
    assert_in(&body, "<small>남은 일 2 | 완료 1</small>");
    // 셀 것이 없는 곳은 점선 칸이고 단계만 보인다
    assert_in(&body, r#"<a class="maptile none" href="/canvas/11"><b>빈 프로젝트</b><small>계획중</small>"#);
    assert_in(&body, "<small>아직 비어 있음</small>");
    // 거래처와 저장소는 조감도에 오르지 않는다
    assert_not_in(&body, r#"class="maptile" href="/canvas/71""#);
    assert_not_in(&body, r#"class="maptile none" href="/canvas/72""#);
}

#[test]
fn test_tile_marks_blocked_and_due() {
    let groups = json!({"area": [], "client": [], "repo": [],
        "project": [{"id": 5, "name": "막힌 일", "todo": 1, "blocked": 1, "done": 2, "stage": "진행중", "due": "2026-11-20"}]});
    let html = Calls::new().ok("pages.canvas_picker", json!([groups])).as_str().unwrap().to_owned();
    assert_in(&html, r#"<b>막힌 일 <span class="mapbad">막힘 1</span></b><small>진행중 | 마감 11/20</small>"#);
    assert_in(&html, r#"<rect class="x" x="75" width="25" height="4"/>"#);
    assert_in(&html, "<small>남은 일 2 | 완료 2</small>");
    assert_in(&html, "없어요"); // 빈 영역 묶음
}

/// 영역 칸은 영역 탭처럼 큰 영역 밑에 작은 영역을 묶는다. 묶음마다 새 줄(.map)이고, 작은 영역 이름 앞에 「큰 > 」이 흐리게 선다.
/// 큰 영역이 목록에 없는 작은 영역은 따로 한 묶음이다. 프로젝트 칸은 한 묶음 그대로다.
#[test]
fn test_area_tiles_group_under_big_area() {
    let a = |id: i64, name: &str, todo: i64, up: Option<i64>| json!({"id": id, "name": name, "todo": todo, "blocked": 0, "done": 1, "stage": "계획중", "parent_id": up});
    let groups = json!({"client": [], "repo": [],
        "area": [a(1, "큰 가", 5, None), a(2, "큰 나", 9, None), a(3, "작은 가", 1, Some(1)), a(4, "작은 나", 7, Some(2)), a(5, "외톨이", 3, Some(99))],
        "project": [{"id": 6, "name": "일 하나", "todo": 1, "blocked": 0, "done": 0}, {"id": 7, "name": "일 둘", "todo": 2, "blocked": 0, "done": 0}]});
    let html = Calls::new().ok("pages.canvas_picker", json!([groups])).as_str().unwrap().to_owned();
    assert_in_order(
        &html,
        &[
            r#"<div class="map"><a class="maptile" href="/canvas/2"><b>큰 나</b>"#,
            r#"<a class="maptile" href="/canvas/4"><b><span class="m">큰 나 &gt; </span>작은 나</b>"#,
            r#"<div class="map"><a class="maptile" href="/canvas/1"><b>큰 가</b>"#,
            r#"<a class="maptile" href="/canvas/3"><b><span class="m">큰 가 &gt; </span>작은 가</b>"#,
            r#"<div class="map"><a class="maptile" href="/canvas/5"><b>외톨이</b>"#,
            r#"<div class="map"><a class="maptile" href="/canvas/7"><b>일 둘</b>"#,
            r#"</a><a class="maptile" href="/canvas/6"><b>일 하나</b>"#,
        ],
    );
    assert_in(&html, r#"영역 <span class="c">5</span>"#);
}

/// 로드맵 보기는 흐름 보기로 합쳐졌다. 어느 보기에도 로드맵 재료가 없다.
#[test]
fn test_no_road_material() {
    let site = Site::start(canvas_routes());
    for q in ["", "&view=road", "&view=board"] {
        assert!(json_get(&site, &format!("/canvas.json?id=10{q}")).1.get("road").is_none(), "{q}");
    }
}

#[test]
fn test_marks_the_menu() {
    assert_in(&Site::start(canvas_routes()).get("/canvas").1, &canvas_nav());
}

/// `(상태, JSON 이면 그 값, 아니면 글)`.
fn json_get(site: &Site, path: &str) -> (u16, Value) {
    let r = site.fetch(path);
    let is_json = r.header("Content-Type").unwrap_or("").starts_with("application/json");
    (r.status, if is_json { r.json() } else { Value::String(r.text()) })
}

#[test]
fn test_page_boots_with_board_inbox_and_places() {
    let site = Site::start(canvas_routes());
    let (code, body) = site.get("/canvas/10");
    assert_eq!(code, 200);
    assert_in(&body, "<h1>시험 스튜디오</h1>");
    assert_in(&body, &format!(r#"href="/canvas">{}캔버스 선택"#, icon("chevron-left")));
    assert_in(&body, r#"href="/canvas/20">큰 영역"#);
    let d = boot(&body);
    assert_eq!(d["board"]["root"]["id"], 10);
    assert_eq!(ids(&d["inbox"]), [50, 51]);
    assert_eq!(ids(&d["logs"]), [60]); // 프로젝트에 붙은 작업일지는 왼쪽에 안 나온다
    let names: BTreeSet<&str> = d["places"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, BTreeSet::from(["시험 스튜디오", "빈 프로젝트", "지난 강의", "거래처 가", "엔진 저장소", "큰 영역"]));
}

#[test]
fn test_titles_cannot_break_out_of_the_data_block() {
    let body = Site::start(canvas_routes()).get("/canvas/10").1;
    assert_not_in(&body, "</script><b>");
    assert_eq!(boot(&body)["board"]["cards"][2]["title"], "오류 안내 </script><b>");
}

#[test]
fn test_policy_allows_only_this_page_script_and_style() {
    let r = Site::start(canvas_routes()).fetch("/canvas/10");
    assert_eq!(r.status, 200);
    let policy = r.header("Content-Security-Policy").unwrap();
    assert_not_in(policy, "unsafe");
    assert_in(policy, "script-src 'self';");
    assert_in(policy, "style-src 'self';");
    // 캔버스 CSS 는 화면 CSS 뒤에 따로 싣는다
    let body = r.text();
    let sheets = caps(&body, r#"<link rel="stylesheet" href=""#, r#"">"#);
    assert_eq!(sheets.len(), 2);
    assert!(sheets[0].starts_with("/a/page.") && sheets[1].starts_with("/a/canvas."), "{sheets:?}");
    assert_eq!(common::asset(sheets[1]).unwrap().0, canvas_css());
    // 머리의 움직임 글과 캔버스 글
    assert_eq!(caps(&body, r#"<script src=""#, r#"""#).len(), 2);
}

#[test]
fn test_no_minute_refresh_while_dragging() {
    assert_not_in(&common::inlined(&Site::start(canvas_routes()).get("/canvas/10").1), "setInterval");
}

#[test]
fn test_menu_marks_the_canvas() {
    assert_in(&Site::start(canvas_routes()).get("/canvas/10").1, &canvas_nav());
}

#[test]
fn test_unknown_boards_are_not_found() {
    let site = Site::start(canvas_routes());
    assert_eq!(site.get("/canvas/999").0, 404);
    assert_eq!(site.get("/canvas/abc").0, 404);
}

#[test]
fn test_json_reads() {
    let site = Site::start(canvas_routes());
    let (code, d) = json_get(&site, "/canvas.json?id=10");
    assert_eq!((code, &d["board"]["root"]["name"], ids(&d["inbox"])), (200, &json!("시험 스튜디오"), vec![50, 51]));
    let (code, d) = json_get(&site, "/canvas.json?q=%EC%B0%BE%EC%9D%84");
    assert_eq!((code, d), (200, json!({"found": found()})));
    let (code, d) = json_get(&site, "/canvas.json?item=22");
    assert_eq!(
        (code, &d["body"], &d["cut"], &d["version"], &d["kind"]),
        (200, &json!("본문 첫 줄\n둘째 줄"), &json!(false), &json!(4), &json!("note"))
    );
}

/// `[[이름#` 뒤에 권하는 제목: 노트 첫 줄 제목과 코드 안의 `#` 줄은 빼고, 적으면 그 제목으로 가는 것만 낸다.
#[test]
fn test_json_lists_headings_of_a_named_note() {
    let body = "# 오류 안내\n\n## 첫 절\n글\n\n```\n# 코드 안\n```\n\n### C# 메모\n\n## [괄호] 절\n\n## 첫 절\n\n## **굵은** 절";
    let note = json!({"id": 22, "kind": "note", "title": "오류 안내", "body": body, "version": 4, "body_parts": 1});
    let one = json!([{"id": 22, "kind": "note", "title": "오류 안내"}]);
    let two = json!([{"id": 22, "kind": "note", "title": "겹침"}, {"id": 23, "kind": "note", "title": "겹침"}]);
    let mut r = canvas_routes();
    r.insert("/names?q=%EC%98%A4%EB%A5%98+%EC%95%88%EB%82%B4&exact=1&limit=5".to_owned(), (200, one));
    r.insert("/names?q=%EA%B2%B9%EC%B9%A8&exact=1&limit=5".to_owned(), (200, two));
    r.insert("/names?q=%EC%97%86%EC%9D%8C&exact=1&limit=5".to_owned(), (200, json!([])));
    r.insert("/item?id=22".to_owned(), (200, note));
    let site = Site::start(r);
    let (code, d) = json_get(&site, "/canvas.json?heads=%EC%98%A4%EB%A5%98+%EC%95%88%EB%82%B4");
    assert_eq!((code, d), (200, json!({"heads": ["첫 절", "C 메모", "굵은 절"]})));
    // 이름이 둘이거나 없으면 빈 목록이다
    assert_eq!(json_get(&site, "/canvas.json?heads=%EA%B2%B9%EC%B9%A8"), (200, json!({"heads": []})));
    assert_eq!(json_get(&site, "/canvas.json?heads=%EC%97%86%EC%9D%8C"), (200, json!({"heads": []})));
}

#[test]
fn test_json_refuses_bad_ids() {
    let site = Site::start(canvas_routes());
    assert_eq!(json_get(&site, "/canvas.json").0, 400);
    assert_eq!(json_get(&site, "/canvas.json?id=abc").0, 400);
    assert_eq!(json_get(&site, "/canvas.json?item=1;2").0, 400);
    assert_eq!(json_get(&site, "/canvas.json?id=999").0, 404);
}

#[test]
fn test_long_body_is_cut_for_the_side_panel() {
    let site = Site::start(put(canvas_routes(), "/item?id=22", with(&canvas_item(), json!({"body": "가".repeat(5000)}))));
    let (code, d) = json_get(&site, "/canvas.json?item=22");
    assert_eq!((code, d["body"].as_str().unwrap().chars().count(), &d["cut"]), (200, 2000, &json!(true)));
}

#[test]
fn test_api_down_shows_the_usual_page() {
    let site = Site::with(canvas_routes(), Opts { api_up: false, ..Opts::default() });
    let (code, body) = site.get("/canvas/10");
    assert_eq!(code, 502);
    assert_in(&body, "연결할 수 없어요");
}

/// `set(re.findall(r"<이름>:([^;}]+)", css))`.
fn values_of(css: &str, name: &str) -> BTreeSet<String> {
    css.match_indices(name)
        .filter_map(|(i, _)| {
            let rest = &css[i + name.len()..];
            let n = rest.find([';', '}']).unwrap_or(rest.len());
            (n > 0).then(|| rest[..n].to_owned())
        })
        .collect()
}

#[test]
fn test_styles_use_design_tokens() {
    let css = canvas_css();
    let sizes = values_of(&css, "font-size:");
    let tokens: BTreeSet<String> = ["xs", "s", "m", "l", "xl"].iter().map(|k| format!("var(--fs-{k})")).collect();
    assert_eq!(sizes.difference(&tokens).collect::<Vec<_>>(), Vec::<&String>::new());
    let radii = values_of(&css, "border-radius:");
    let tokens: BTreeSet<String> = ["s", "m", "l"].iter().map(|k| format!("var(--r-{k})")).collect();
    assert_eq!(radii.difference(&tokens).collect::<Vec<_>>(), [&"50%".to_owned()]);
}

// ---- Whiteboard ----

/// 캔버스에는 흐름 보기가 없다. 판 하나뿐이고 일 목록(work)을 싣지 않는다.
#[test]
fn test_canvas_has_no_flow() {
    let site = Site::start(work_routes());
    let (code, d) = json_get(&site, "/canvas.json?id=10");
    assert_eq!((code, d.get("work").is_some()), (200, false));
    let body = site.get("/canvas/10").1;
    assert_not_in(&body, ">흐름</a>");
    assert_not_in(&body, "view=board");
}

/// 고르기 화면에 저장소 프로젝트와, 하위가 모두 저장소인 영역은 없다. 영역에 바로 붙은 일이 있어도 숨긴다(사용자 결정 11/16).
/// 하위는 영역 페이지의 children 이라 parent 로 이은 것과 area 로 이은 것을 같이 센다.
#[test]
fn test_picker_hides_dev() {
    let child = |id: i64, sub: &str| json!({"id": id, "name": "하위", "subkind": sub, "status": "active", "stage": "진행중"});
    let page = |kids: Value| json!({"project": {"id": 20, "name": "큰 영역", "subkind": "area", "children": kids}});
    let dev = json!({"root": root(20, "큰 영역", json!({"subkind": "area"})), "links": [], "spots": {}, "children": [],
                     "cards": [card(90, "task", "영역에 바로 붙은 일", 20, json!({}))]});
    let routes = put(put(canvas_routes(), "/board?id=20", dev), "/project?id=20", page(json!([child(72, "repo"), child(73, "repo")])));
    let body = Site::start(routes).get("/canvas").1;
    assert_not_in(&body, "엔진 저장소");
    assert_not_in(&body, "큰 영역");
    // 사람이 다루는 하위가 하나라도 있으면 그대로 보인다
    let mixed = put(canvas_routes(), "/project?id=20", page(json!([child(72, "repo"), child(30, "project")])));
    assert_in(&Site::start(mixed).get("/canvas").1, "큰 영역");
    // 서랍은 판의 줄이 아니라 세지 않는다: 저장소와 서랍만 둔 영역도 숨고, 서랍만 둔 영역은 하위 없는 영역처럼 보인다
    let with_drawer = put(canvas_routes(), "/project?id=20", page(json!([child(72, "repo"), child(74, "drawer")])));
    assert_not_in(&Site::start(with_drawer).get("/canvas").1, "큰 영역");
    let only_drawer = put(canvas_routes(), "/project?id=20", page(json!([child(74, "drawer")])));
    assert_in(&Site::start(only_drawer).get("/canvas").1, "큰 영역");
    assert_in(&Site::start(put(canvas_routes(), "/project?id=20", page(json!([])))).get("/canvas").1, "큰 영역");
    assert_in(&Site::start(canvas_routes()).get("/canvas").1, "큰 영역");
}
