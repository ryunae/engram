//! 보드 화면 시험의 앞 묶음(board-1). `Board`, `Notes`, `Journal`, `Markdown`, `Bots`,
//! `SaidBy`, `Views`. 가짜 API 를 두고 화면(실행 파일)을 띄워 HTTP 로 보거나, 화면 함수를 `--calls` 로 부른다.
//!
//! 공용 고정 값과 화면 띄우기는 `common/board.rs`(board-2, board-3 도 쓴다). 시험 이름은 `<묶음>_<시험 이름>` 이다.
//! 새로 고침 스크립트를 돌리는 두 시험은 `browser_board.rs` 에 있다(입력은 `board::box_script`, `board::refresh_script`).

mod common;

use std::collections::HashMap;

use common::board::*;
use common::{Calls, inlined, md_check, with};
use engram_testkit::time::Dt;
use engram_testkit::{Tmp, Value, json};

fn tick(cls: &str, id: i64, title: &str, badge: &str) -> String {
    tick_li(cls, id, title, badge)
}

fn opts_owner(owner: &'static str) -> Opts {
    Opts { owner: Some(owner), ..Opts::default() }
}

/// `Board.board(routes)`. 화면을 띄우고 `/?at=2026-10-27` 의 main.
fn board_at(routes: Routes, o: Opts) -> (Web, String) {
    let w = Web::with(routes, o);
    let (code, body) = w.get(&format!("/?at={DAY27}"));
    assert_eq!(code, 200);
    (w, main_of(&body))
}

fn board_main(routes: Routes) -> String {
    board_at(routes, Opts::default()).1
}

/// `<details` 뒤가 ` id=` 가 아닌 것의 수. `re.findall(r"<details(?! id=)", main)`.
fn details_without_id(main: &str) -> usize {
    main.match_indices("<details").filter(|(i, _)| !main[i + 8..].starts_with(" id=")).count()
}

// ======== Board ========

#[test]
fn board_test_outside_calendar_events_join_the_event_card() {
    let w = Web::start(board());
    let before = card_of(&w.main(&format!("/?at={DAY27}")), "event");
    let one = |title: &str, day: &str, at: Value| json!({"calendar": "개인", "title": title, "day": day, "end_day": null, "starts_at": at, "ends_at": null});
    let file = json!({"v": 1, "read_at": "2026-10-27T09:00:00+09:00", "timezone": "Asia/Seoul", "calendars": ["개인"],
        "events": [one("새벽 운동", DAY27, json!("00:10:00")), one("다른 날", "2026-10-28", Value::Null)]});
    std::fs::create_dir_all(w.opens().parent().unwrap()).unwrap();
    std::fs::write(w.opens().with_file_name("calendar.json"), file.to_string()).unwrap();
    let after = card_of(&w.main(&format!("/?at={DAY27}")), "event");
    // 글 페이지가 없어 제목은 일정 화면의 그날로 간다
    let row = r#"<span class="tm">00:10</span><a href="/events?m=2026-10&amp;d=2026-10-27">새벽 운동</a><span class="evspan evc"><i class="ca1"></i>개인</span>"#;
    assert!(after.contains(row) && !after.contains("다른 날"), "{after}");
    assert_eq!(after.matches("<li").count(), before.matches("<li").count() + 1);
}

#[test]
fn board_test_today_board_draws_are_counted_one_line_a_day() {
    let w = Web::start(board());
    std::fs::create_dir_all(w.opens().parent().unwrap()).unwrap();
    // 오늘 대시보드를 그릴 때마다 그날 줄(날짜, 그린 수, 0.5초 넘은 수, 0)을 고친다. 다른 날·주간은 세지 않는다
    w.get("/");
    w.get("/");
    w.get(&format!("/?view=week&at={AT}"));
    w.get(&format!("/?at={AT}"));
    let line = w.board_days();
    let f: Vec<&str> = line.trim_end().split('\t').collect();
    assert!(line.lines().count() == 1 && f.len() == 4 && f[1] == "2" && f[3] == "0", "{line:?}");
}

#[test]
fn board_test_board_tiles_and_pills() {
    let w = Web::start(board());
    let (code, body) = w.get("/");
    assert_eq!(code, 200);
    has(&body, r#"<body class="board">"#);
    let main = main_of(&body);
    hasnt(&main, "<h1>대시보드</h1>");
    hasnt(main.split(r#"<div class="bar">"#).next().unwrap(), r#"class="pill"#);
    hasnt(&main, r#"href="/status">시스템"#);
    hasnt(&main, r#"<div class="tiles">"#);
    has(&main, r#"<p class="key">기호"#);
    hasnt(&main, r#"<div class="period">"#);
    has(&main, r#"<section class="card task">"#);
    has(&main, r#"<section class="card event">"#);
    has(&main, r#"class="fold""#);
    let week = w.main(&format!("/?view=week&at={AT}"));
    in_order(&week, &[r#"<span class="sub">할 일</span>"#, r#"<span class="sub">일정</span>"#, r#"<span class="sub">분류</span>"#]); // 프로젝트 칸은 넷을 아우르는 「분류」다(2026-11-09)
    hasnt(&week, r#"href="/status">시스템"#);
    has(&week, format!(r#"<a class="pill warn" href="/notes?tag={TRIAGE}&amp;who=all">확인 필요 1</a>"#));
    has(&week, r#"<a href="/status">상태 <span class="ok">정상</span></a></p>"#);
    has(&main, r#"<p class="f">백업 10/27 21:00 | 복원 점검 10/27 03:00 통과"#);
    has(&main, r#"<a href="/status">상태 <span class="ok">정상</span></a></p>"#);
    let (w, warn) = board_at(board(), Opts { status: with(&status(), json!({"overall": "주의"})), ..Opts::default() });
    hasnt(&warn, "시스템 주의");
    has(&warn, r#"<a href="/status">상태 <span class="warn">주의</span></a></p>"#);
    let week_warn = w.main(&format!("/?view=week&at={AT}"));
    hasnt(&week_warn, r#"href="/status">시스템"#);
    has(&week_warn, r#"<a href="/status">상태 <span class="warn">주의</span></a></p>"#);
    for path in ["/tasks", "/events"] {
        has(w.body(path), r#"<body class="board">"#);
    }
}

#[test]
fn board_test_task_tile() {
    let mut c = Calls::new();
    let mut shown = |p: &Value| shown_tile(&mut c, json!({"href": "/tasks", "name": "할 일"}), "pages.task_tile", view_data(p, json!({})));
    assert_eq!(shown(&p27()), tile("tile hot", "/tasks", "할 일", 7, "밀림 1 | 오늘 완료 1"));
    let calm = with(&p27(), json!({"tasks": tasks27().into_iter().filter(|t| t["id"] != 20).collect::<Vec<_>>()}));
    assert_eq!(shown(&calm), tile("tile", "/tasks", "할 일", 6, "밀림 0 | 오늘 완료 1"));
    assert_eq!(shown(&period(DAY27, None, None, json!({}))), tile("tile empty", "/tasks", "할 일", 0, "오늘 없음"));
}

#[test]
fn board_test_event_tile() {
    let mut c = Calls::new();
    let mut shown = |p: Value| shown_tile(&mut c, json!({"href": "/events", "name": "일정"}), "pages.event_tile", view_data(&p, json!({})));
    assert_eq!(shown(p27()), tile("tile", "/events", "일정", "15:00", "치과 외 1"));
    assert_eq!(
        shown(with(&p27(), json!({"events": [pevent(32, "휴가", DAY27, Value::Null)]}))),
        tile("tile", "/events", "일정", "종일", "휴가")
    );
    assert_eq!(shown(with(&p27(), json!({"events": []}))), tile("tile empty", "/events", "일정", 0, "오늘 없음"));
    // 여러 날 일정(054): 그날이 가운데 날이면 「종일」, 끝날이면 「~끝 시각」이다
    let stay = |nth: i64| {
        json!({"id": 33, "title": "케니스테이", "day": "2026-10-26", "end_day": "2026-10-28", "starts_at": "15:00:00", "ends_at": "11:00:00",
               "on": DAY27, "nth": nth, "of": 3})
    };
    assert_eq!(shown(with(&p27(), json!({"events": [stay(2)]}))), tile("tile", "/events", "일정", "종일", "케니스테이"));
    assert_eq!(shown(with(&p27(), json!({"events": [stay(3)]}))), tile("tile", "/events", "일정", "~11:00", "케니스테이"));
}

#[test]
fn board_test_project_tile_and_page() {
    let mut c = Calls::new();
    let projects = json!({"project": [listed_row(1, "engram", json!({})), listed_row(2, "가계 부", json!({}))],
                          "client": [sub(10, "거래처 가", "client")], "repo": [sub(11, "저장소 가", "repo"), sub(12, "저장소 나", "repo")]});
    let t = json!({"href": "/projects", "name": "프로젝트"});
    let shown = shown_tile(&mut c, t.clone(), "pages.project_tile", view_data(&p27(), json!({"projects": projects})));
    assert_eq!(shown, tile("tile", "/projects", "프로젝트", 2, "거래처 1 | 저장소 2"));
    let w = Web::start(board());
    let (code, body) = w.get("/projects");
    assert_eq!(code, 200);
    let main = main_of(&body);
    // 거래처, 저장소는 접힌 묶음이 아니라 탭이다(2026-11-09). 탭과 종류별 목록은 board_test_projects_page_has_kind_tabs.
    in_order(&main, &["<h1>분류</h1>", r#"href="/project/1""#, r#"href="/project/2""#, r#"href="/inbox""#, "인박스</span>"]);
    hasnt(&main, r#"<details id="area">"#);
    let empty =
        shown_tile(&mut c, t, "pages.project_tile", view_data(&p27(), json!({"projects": {"project": [], "client": [], "repo": []}})));
    assert_eq!(empty, tile("tile empty", "/projects", "프로젝트", 0, "아직 없어요"));
    let none = board().set("/projects", json!([])).set("/projects?subkind=client", json!([])).set("/projects?subkind=repo", json!([]));
    let w = Web::start(none);
    has(w.main("/projects"), "아직 없어요");
}

/// 영역, 거래처, 저장소도 이 화면에서 만든다(2026-11-09). 메뉴와 제목은 넷을 아우르는 「분류」이고, 종류마다 탭과
/// 그 종류 전용 만들기 칸이 있다. 하나도 없는 종류도 탭이 보여 첫 것을 만들 수 있다.
#[test]
fn board_test_projects_page_has_kind_tabs() {
    let w = Web::start(board());
    let (code, body) = w.get("/projects");
    assert_eq!(code, 200);
    let nav = body.split_once("<nav").unwrap().1.split_once("</nav>").unwrap().0;
    has(nav, "분류");
    hasnt(nav, "프로젝트<");
    let main = main_of(&body);
    in_order(
        &main,
        &[
            "<h1>분류</h1>",
            r#"<div class="seg kinds"><a href="/projects" class="on">프로젝트 2</a>"#,
            r#"<a href="/projects?kind=area">영역 0</a>"#,
            r#"<a href="/projects?kind=client">거래처 1</a>"#,
            r#"<a href="/projects?kind=repo">저장소 2</a>"#,
            r#"<a href="/projects?kind=person">사람 0</a>"#,
            r#"<a href="/projects?kind=place">장소 0</a></div>"#,
            r#"<form class="pnew fields" data-kind="project">"#,
            r#"placeholder="새 프로젝트 이름""#,
            r#"<button class="pri">프로젝트 만들기</button>"#,
            r#"href="/project/1""#,
            r#"<a class="lr" href="/inbox" rel="noreferrer"><span class="lt">인박스</span>"#,
        ],
    );
    hasnt(&main, r#"<select name="subkind""#);
    hasnt(&main, r#"<details id="client">"#);
    hasnt(&main, r#"href="/project/10""#);

    let repo = w.main("/projects?kind=repo");
    in_order(
        &repo,
        &[
            "<h1>분류</h1>",
            r#"<a href="/projects">프로젝트 2</a>"#,
            r#"<a href="/projects?kind=repo" class="on">저장소 2</a>"#,
            r#"<form class="pnew fields" data-kind="repo">"#,
            r#"placeholder="새 저장소 이름""#,
            r#"<button class="pri">저장소 만들기</button>"#,
            r#"href="/project/11""#,
            r#"href="/project/12""#,
        ],
    );
    for gone in [r#"href="/project/1""#, r#"href="/project/10""#, "card review", "인박스</span>"] {
        hasnt(&repo, gone);
    }

    let area = w.main("/projects?kind=area");
    in_order(
        &area,
        &[
            r#"<a href="/projects?kind=area" class="on">영역 0</a>"#,
            r#"placeholder="새 영역 이름""#,
            r#"<button class="pri">영역 만들기</button>"#,
            "아직 없어요",
        ],
    );
    has(w.main("/projects?kind=team"), r#"<a href="/projects" class="on">프로젝트 2</a>"#);
}

#[test]
fn board_test_review_rows_pick_quiet_projects() {
    let mut c = Calls::new();
    let today = "2026-11-03";
    let at = |id: Value, name: &str, last: Value| with(&listed_row(id, name, json!({})), json!({"last_at": last}));
    let rows = vec![
        at(json!(1), "열나흘", json!("2026-10-20T10:00:00+09:00")),
        at(json!(2), "열사흘", json!("2026-10-21T23:59:00+09:00")),
        at(json!(3), "기록 없음", Value::Null),
        listed_row(4, "옛 API", json!({})),
        at(Value::Null, "(없음)", json!("2026-01-01T00:00:00+09:00")),
        at(json!(6), "오래됨", json!("2026-09-01T09:00:00+09:00")),
        at(json!(7), "UTC 로 옴", json!("2026-10-19T16:00:00+00:00")),
        at(json!(8), "UTC 로 와서 하루 뒤", json!("2026-10-20T15:00:00+00:00")),
        // 원고와 자료집은 메뉴 「원고」로만 들어가니 검토 대상이 아니다. 대시보드와 분류 화면이 같은 수를 센다
        with(&at(json!(9), "오래된 원고", json!("2026-09-01T09:00:00+09:00")), json!({"type": "원고"})),
        with(&at(json!(10), "오래된 자료집", json!("2026-09-01T09:00:00+09:00")), json!({"type": "자료집"})),
    ];
    let picked = c.ok("pages.review_rows", json!([rows, today]));
    let names: Vec<&str> = picked.as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["오래됨", "열나흘", "UTC 로 옴"]);
    let main = c.ok("pages.projects_page", json!([{"project": rows, "client": [], "repo": [], "area": []}, today]));
    let main = main.as_str().unwrap();
    let review = main.split_once(r#"<section class="card review" id="review">"#).unwrap().1.split_once("</section>").unwrap().0;
    in_order(
        main,
        &[
            r#"<section class="card review" id="review"><h2>검토할 프로젝트 <span class="c">3</span></h2>"#,
            r#"href="/project/6""#,
            "마지막 기록 9/1 | 63일 전",
            r#"href="/project/1""#,
            r#"href="/project/7""#,
            "14일 동안 기록이 없는 프로젝트예요.",
            r#"<p class="said" role="status"></p>"#,
            r#"<section class="card project">"#,
        ],
    );
    has(
        review,
        concat!(
            r#"<li data-pid="6"><span></span><span><a href="/project/6">오래됨</a></span>"#,
            r#"<span class="badge">마지막 기록 9/1 | 63일 전</span><span class="rv">"#,
            r#"<button type="button" data-rv="keep">계속</button><button type="button" data-rv="hold">보류</button>"#,
            r#"<button type="button" data-rv="finish">완료</button></span></li>"#
        ),
    );
    assert_eq!(review.matches(r#"<span class="badge">마지막 기록 10/20 | 14일 전</span>"#).count(), 2);
    for name in ["열사흘", "기록 없음", "옛 API", "(없음)", "하루 뒤"] {
        hasnt(review, name);
    }
    let quiet = c.ok("pages.projects_page", json!([{"project": rows[1..5], "client": [], "repo": [], "area": []}, today]));
    hasnt(quiet.as_str().unwrap(), "card review");
    hasnt(quiet.as_str().unwrap(), "검토할");
}

#[test]
fn board_test_projects_page_keeps_paused_and_ended() {
    let shelf = |id: Value, name: &str, status: Value, stage: Value| {
        with(&listed_row(id, name, json!({})), json!({"status": status, "stage": stage}))
    };
    let every = json!([
        listed_row(1, "engram", json!({})),
        shelf(json!(3), "멈춘 일", json!("보류"), json!("보류")),
        shelf(json!(4), "쉬는 거래", json!("일시중지"), json!("보류")),
        shelf(json!(5), "완료한 일", json!("완료"), json!("완료")),
        shelf(json!(6), "치운 일", json!("보관"), json!("보관")),
        shelf(Value::Null, "(없음)", Value::Null, Value::Null)
    ]);
    let w = Web::start(board().set("/projects?all=1", every));
    let main = w.main("/projects");
    let resume = r#"<span class="rv"><button type="button" data-rv="resume">다시 진행</button></span></li>"#;
    in_order(
        &main,
        &[
            r#"<section class="card project">"#,
            r#"href="/project/1""#,
            r#"<details id="paused"><summary>보류 2</summary>"#,
            &format!(r#"<li data-pid="3"><span></span><span><a href="/project/3">멈춘 일</a></span><span></span>{resume}"#),
            &format!(
                r#"<li data-pid="4"><span></span><span><a href="/project/4">쉬는 거래</a></span><span class="badge">일시중지</span>{resume}"#
            ),
            r#"<details id="ended"><summary>완료/보관 2</summary>"#,
            r#"href="/project/5""#,
            r#"href="/project/6""#,
        ],
    );
    // 「다시 진행」의 알림 줄은 접힌 칸 뒤에 있다. 거래처 묶음은 탭이 됐다(2026-11-09)
    assert!(main.split(r#"<details id="ended">"#).nth(1).unwrap().contains(r#"<p class="said" role="status"></p>"#));
    hasnt(&main, r#"data-pid="1""#);
    let w = Web::start(board());
    let quiet = w.main("/projects");
    hasnt(&quiet, r#"id="paused""#);
    hasnt(&quiet, r#"id="ended""#);
}

#[test]
fn board_test_board_points_to_review() {
    // 대시보드의 오늘은 API 가 준 오늘(P27 은 10/27)이다
    let ago = |days: i64| format!("{}T10:00:00+09:00", iso(day_of(DAY27).days(-days)));
    let rows = [
        with(&listed_row(1, "engram", json!({"todo": 1})), json!({"last_at": ago(20)})),
        with(&listed_row(2, "가계 부", json!({"todo": 2})), json!({"last_at": ago(1)})),
    ];
    let main = board_main(board().set("/projects", json!(rows)));
    has(between(&main, r#"<p class="fold">"#, "</p>").unwrap(), r#"<a class="chip" href="/projects">할 일 남은 프로젝트 2</a>"#);
    has(
        between(&main, r#"<p class="fold attn" aria-label="확인할 것">"#, "</p>").unwrap(),
        r##"<a class="pill warn" href="/projects#review">검토할 프로젝트 1</a>"##,
    );
    let month_ago = Dt::now_kst().days(-30).fmt("%Y-%m-%dT%H:%M:%S+09:00");
    let w = Web::start(board().set("/projects", json!([with(&rows[0], json!({"last_at": month_ago}))])));
    has(w.main("/projects"), r#"<section class="card review" id="review">"#); // /projects 는 화면의 오늘
    let fresh = board_main(board().set("/projects", Value::Array(rows.iter().map(|r| with(r, json!({"last_at": ago(13)}))).collect())));
    hasnt(&fresh, "검토할 프로젝트");
    hasnt(board_main(board()), "검토할 프로젝트");
}

/// 다시 보기 카드(2026-12-15). 노트에 ==강조== 해 둔 글 몇 줄이 오늘 화면 오른쪽 칸 맨 아래에 온다. 숫자는 없고, 없거나 못 읽으면 카드가 없다.
#[test]
fn board_test_today_shows_highlighted_lines_again() {
    let api = format!("/highlights?day={}", now_day());
    let rows = json!([{"id": 42, "title": "읽은 <책>", "text": "**굵은** <문장>"}, {"id": 43, "title": "", "text": "둘째 문장"}]);
    let w = Web::start(board().set(&api, rows));
    let main = w.main("/");
    has(
        &main,
        r#"<section class="card again"><h2>다시 보기</h2><ul class="agl"><li class="agi"><span class="what">굵은 &lt;문장&gt;</span><a class="ags" href="/item/42">읽은 &lt;책&gt;</a></li><li class="agi"><span class="what">둘째 문장</span><a class="ags" href="/item/43">제목 없음</a></li></ul></section></div>"#,
    );
    hasnt(w.main(&format!("/?at={DAY27}")), "card again");
    hasnt(Web::start(board()).main("/"), "card again");
    hasnt(Web::start(board().set(&api, json!([]))).main("/"), "card again");
    hasnt(Web::start(board().fail(&api, 500, json!({"error": "boom"}))).main("/"), "card again");
}

/// PM 의 확정할 점검 수는 오늘 대시보드의 확인할 것 줄에만 붙는다. 0이거나 못 읽으면 없고, 화면은 그대로 뜬다.
#[test]
fn board_pm_waiting_chip() {
    let told =
        |count: Value, error: Value| json!({"on": true, "ready": true, "count": count, "error": error, "room": "https://room.example"});
    let w = Web::start(board().set("/pm/waiting", told(json!(3), json!(null))));
    has(w.main("/"), r#"<a class="pill warn" href="https://room.example/check" rel="noreferrer">확정할 점검 3</a>"#);
    hasnt(w.main("/?at=2026-10-20"), "확정할 점검");
    hasnt(Web::start(board().set("/pm/waiting", told(json!(0), json!(null)))).main("/"), "확정할 점검");
    hasnt(Web::start(board().set("/pm/waiting", told(json!(null), json!("connect")))).main("/"), "확정할 점검");
}

/// 프로젝트 화면의 「PM에서 열기」(2027-01-02). 기다리는 점검이 없어도 있고, PM 주소를 못 읽으면 줄만 없다.
#[test]
fn project_page_opens_in_pm() {
    let told = json!({"on": true, "ready": true, "count": 0, "error": null, "room": "https://room.example"});
    let w = Web::start(board().set("/pm/waiting", told));
    let go = r#"</a><a class="go" href="https://room.example/project/2" rel="noreferrer">PM에서 열기"#;
    in_order(&w.main("/project/2"), &["캔버스로 보기", go]);
    let without = Web::start(board()).main("/project/2");
    has(&without, "캔버스로 보기");
    hasnt(&without, "PM에서 열기");
}

/// 받은 줄 알림(2026-12-15). 아직 표에 안 넣은 줄이 있는 노트마다 오늘 화면 맨 위 확인할 것 줄에 칩 하나(2026-12-16 부터 칩). 없으면 칩이 없고 다른 날에는 읽지도 않는다.
#[test]
fn board_test_today_says_received_rows_in_one_line() {
    let link = |id: i64, item: i64, kind: &str, title: &str, pending: Value| json!({"id": id, "item_id": item, "kind": kind, "title": title, "pending": pending});
    let shares = json!([
        link(1, 42, "form", "모임 <안내>", json!(2)),
        link(2, 42, "form", "모임 <안내>", json!(1)),
        link(3, 42, "read", "모임 <안내>", json!(4)),
        link(4, 43, "read", "의견만", json!(1)),
        link(5, 44, "form", "빈 함", json!(0)),
        link(6, 45, "read", "의견 칸 없는 링크", Value::Null),
    ]);
    let w = Web::start(board().set("/shares", shares.clone()));
    let main = w.main("/");
    let line = between(&main, r#"<p class="fold attn" aria-label="확인할 것">"#, "</p>").unwrap();
    has(line, r##"<a class="pill warn got" href="/item/42#inbox">받은 줄 3, 의견 4 | <span>모임 &lt;안내&gt;</span></a>"##);
    has(line, r##"<a class="pill warn got" href="/item/43#inbox">의견 1 | <span>의견만</span></a>"##);
    assert_eq!(main.matches("pill warn got").count(), 2, "빈 함과 의견 칸 없는 링크는 칩이 없다");
    // 다른 확인할 것과 같은 줄에 서고 맨 앞이다
    let both = Web::start(board().set("/shares", shares.clone()).set("/inbox", json!([said()]))).main("/");
    let line = between(&both, r#"<p class="fold attn" aria-label="확인할 것">"#, "</p>").unwrap();
    assert!(line.starts_with(r#"<a class="pill warn got""#) && both.matches("fold attn").count() == 1, "{line}");
    hasnt(w.main(&format!("/?at={DAY27}")), "pill warn got");
    hasnt(Web::start(board()).main("/"), "pill warn got");
    hasnt(Web::start(board().set("/shares", json!([]))).main("/"), "pill warn got");
    // 노트의 받은 줄 함이 그 칩이 가리키는 곳이다
    has(w.body("/item/42"), r#"<div class="inbox" id="inbox" data-item="42" hidden></div>"#);
    // 본문에 「inbox」 제목이 있어도 그 id 는 받은 줄 함의 것 하나뿐이다(제목은 inbox-2)
    let titled = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": "## inbox\n\n글"}));
    let body = Web::start(board().set("/item?id=42", titled)).body("/item/42");
    assert_eq!((body.matches(r#"id="inbox""#).count(), body.matches(r#"id="inbox-2""#).count()), (1, 1));
}

#[test]
fn board_test_board_lists_on_web() {
    let mut tasks: Vec<Value> = (1..=5).map(|n| ptask(50 + n, &format!("보통 일 {n}"), DAY27, json!({}))).collect();
    tasks.extend([ptask(60, "늦은 일 가", "2026-10-24", json!({})), ptask(61, "늦은 일 나", "2026-10-25", json!({}))]);
    let main = board_main(board().set(P27_PATH, with(&p27(), json!({"tasks": tasks, "undated": []}))));
    hasnt(&main, r#"<div class="lists">"#);
    let tasks = card_of(&main, "task");
    let h2 = format!(r#"<h2>할 일 <span class="c">남음 7</span><a class="more" href="/tasks">더보기{}</a></h2>"#, icon("chevron-right"));
    in_order(&tasks, &[&h2, "늦은 일 가", "늦은 일 나", "보통 일 1", "보통 일 2", "보통 일 3", "보통 일 4", "보통 일 5"]);
    hasnt(&main, r#"class="card project""#);
    has(&main, r#"<a class="chip" href="/projects">할 일 남은 프로젝트 3</a>"#);
    hasnt(&main, r#"href="/project/10""#);
    hasnt(&main, "이어진 할 일이 없어요");
}

/// 대시보드 할 일 줄: 막힌 일은 종류 칩(종류가 없으면 막힘)이 곁 글 맨 앞에, 안 끝난 앞일은 「앞일: 제목」 흐린 글이 뒤에 선다.
/// 칩은 막힌 일에만 달고, 오래 미룬 일의 hot 색은 그대로다.
#[test]
fn board_test_task_rows_show_block_kind_and_before() {
    let tasks = json!([
        ptask(80, "막힌 일", DAY27, json!({"status": "blocked"})),
        ptask(81, "정할 일", DAY27, json!({"status": "blocked", "block_kind": "decision"})),
        ptask(82, "대기 중인 일", DAY27, json!({"before": [{"id": 9, "title": "먼저 할 일"}]})),
        ptask(83, "오래 미룬 일", "2026-10-20", json!({"status": "blocked", "block_kind": "hold", "moves": 6})),
        ptask(84, "보통 일", DAY27, json!({})),
    ]);
    let task = card_of(&board_main(board().set(P27_PATH, with(&p27(), json!({"tasks": tasks, "undated": []})))), "task");
    has(&task, r#"<span>막힌 일</span><span class="badge"><span class="state blocked">막힘</span> 오늘까지</span>"#);
    has(&task, r#"<span>정할 일</span><span class="badge"><span class="state decision">결정 대기</span> 오늘까지</span>"#);
    has(&task, r#"<span>대기 중인 일</span><span class="badge">오늘까지 | 먼저 할 일: 먼저 할 일</span>"#);
    has(&task, r#"<span>오래 미룬 일</span><span class="badge hot"><span class="state hold">보류</span> 미룸 6번 | 10/20부터</span>"#);
    has(&task, r#"<span>보통 일</span><span class="badge">오늘까지</span>"#);
    assert_eq!(task.matches(r#"<span class="state"#).count(), 3, "칩은 막힌 일에만");
}

#[test]
fn board_test_task_rows_say_their_project() {
    let reels = "리본스튜디오 <프로토타입> 테스트";
    let tasks = json!([
        with(&ptask(50, "양산점 수업 오류", DAY27, json!({})), json!({"project": reels})),
        with(&ptask(51, "인박스 일", DAY27, json!({})), json!({"project": null})),
        with(
            &ptask(53, "끝낸 프로젝트 일", DAY27, json!({"status": "done", "done_at": "2026-10-27T21:05:00+09:00"})),
            json!({"project": "engram"})
        )
    ]);
    let undated = json!([{"id": 52, "title": "날짜 없는 프로젝트 일", "status": "todo", "project": "engram"}]);
    let task = card_of(&board_main(board().set(P27_PATH, with(&p27(), json!({"tasks": tasks, "undated": undated})))), "task");
    // 남은 일의 프로젝트 이름은 할 일 화면처럼 제목 뒤 칩이다. 줄 위 묶음 제목은 없고, 칩이 상세 화면으로 간다
    in_order(
        &task,
        &[
            "<span>인박스 일</span>",
            r#"<span>양산점 수업 오류&ensp;<a class="pj" href="/project/%EB%A6%AC%EB%B3%B8%EC%8A%A4%ED%8A%9C%EB%94%94%EC%98%A4%20%3C%ED%94%84%EB%A1%9C%ED%86%A0%ED%83%80%EC%9E%85%3E%20%ED%85%8C%EC%8A%A4%ED%8A%B8">리본스튜디오 &lt;프로토타입&gt; 테스트</a></span>"#,
        ],
    );
    hasnt(&task, r#"class="grp""#);
    hasnt(&task, "날짜 없는 프로젝트 일"); // 날짜 없는 일은 일간 목록에 안 나온다
    has(&task, r#"<span>끝낸 프로젝트 일&ensp;<span class="pj">engram</span></span>"#);
    let mut c = Calls::new();
    let week = c.ok("pages.task_bujo", json!([["open", with(&ptask(60, "주간 일", AT, json!({})), json!({"project": "가계 부"})), ""]]));
    has(week.as_str().unwrap(), r#"<span>주간 일&ensp;<span class="pj">가계 부</span></span>"#);
    let old = c.ok("pages.task_bujo", json!([["open", ptask(61, "옛 API 일", AT, json!({})), ""]]));
    hasnt(old.as_str().unwrap(), r#"class="pj""#);
    let w = Web::start(board());
    has(w.main("/tasks"), r#"<span class="pj">engram</span>"#); // 할 일 화면은 때로 묶고 프로젝트를 이름표로 적는다
    has(w.page("/"), ".pj{display:inline-block;max-width:14em;overflow:hidden;overflow:clip;text-overflow:ellipsis");
}

#[test]
fn board_test_day_tail_is_the_project_or_the_area() {
    let tasks = json!([
        with(&ptask(70, "둘 다", DAY27, json!({})), json!({"project": "Engram", "area": "건강"})),
        with(&ptask(71, "영역만", DAY27, json!({})), json!({"project": null, "area": "아버지"})),
        with(&ptask(72, "없는 일", DAY27, json!({})), json!({"project": null})),
        with(&ptask(73, "같은 곳", DAY27, json!({})), json!({"project": "Engram"})),
        with(&ptask(74, "숫자 이름", DAY27, json!({})), json!({"project": "2026"}))
    ]);
    // 함께 받은 목록에 있는 곳은 번호로 잇는다. 숫자뿐인 이름을 이름으로 이으면 그 번호의 다른 항목이 열린다
    let routes = board()
        .set("/projects?subkind=client", json!([sub(13, "2026", "client")]))
        .set("/projects?subkind=area", json!([sub(21, "아버지", "area"), sub(22, "2026", "area")]))
        .set(P27_PATH, with(&p27(), json!({"tasks": tasks, "undated": []})));
    let task = card_of(&board_main(routes), "task");
    // 어디에도 안 속한 일이 맨 위, 그 아래로 같은 곳의 일끼리 모인다. 곳 이름은 줄마다 제목 뒤 칩이다
    in_order(
        &task,
        &[
            "<span>없는 일</span>",
            r#"<span>둘 다&ensp;<a class="pj" href="/project/Engram">Engram</a></span>"#,
            r#"<span>같은 곳&ensp;<a class="pj" href="/project/Engram">Engram</a></span>"#,
            r#"<span>영역만&ensp;<a class="pj" href="/project/21">아버지</a></span>"#,
            r#"<span>숫자 이름&ensp;<a class="pj" href="/project/13">2026</a></span>"#,
        ],
    );
    assert_eq!(task.matches(r#"class="pj""#).count(), 4);
    hasnt(&task, r#"class="grp""#);
    hasnt(&task, "건강");
    hasnt(&task, "프로젝트 없음");
    hasnt(&task, "grokbot");
    hasnt(&task, "devbot");
}

#[test]
fn board_test_phone_layout_css() {
    let w = Web::start(board());
    let body = w.page("/");
    let phone = body.split_once("@media (max-width:767px){").unwrap().1.split("</style>").next().unwrap();
    for rule in [".tiles{grid-template-columns:repeat(auto-fit,minmax(6.75em,1fr))}", PHONE_NAV] {
        has(phone, rule);
    }
    for hidden in [".lists{display:none}", ".card{display:none}", ".grid{display:none}"] {
        hasnt(phone, hidden);
    }
}

#[test]
fn board_test_nav_links() {
    let w = Web::start(board());
    for path in PAGES {
        w.clear();
        let body = w.body(path);
        let nav = body.split(r#"<main id="main">"#).next().unwrap();
        let first = if path != "/" {
            format!(r#"<a href="/" class="">{}대시보드</a>"#, nav_icon("/"))
        } else {
            format!(r#"<a href="/" class="on" aria-current="page">{}대시보드</a>"#, nav_icon("/"))
        };
        in_order(
            nav,
            &[
                &first,
                r#"href="/inbox""#,
                r#"href="/tasks""#,
                r#"href="/events""#,
                r#"href="/notes""#,
                r#"href="/projects""#,
                r#"href="/status""#,
            ],
        );
        assert!(!nav.contains(r#"href="/project/"#), "{path}");
        assert_eq!(w.seen().iter().filter(|p| *p == "/days").count(), 0, "{path}");
    }
    let body = w.body("/");
    let nav = body.split(r#"<main id="main">"#).next().unwrap();
    in_order(nav, &[r#"href="/" class="on""#, r#"href="/status""#]);
    hasnt(nav, "지난 날");
    hasnt(nav, r#"href="/day/"#);
    has(w.body("/project/2").split(r#"<main id="main">"#).next().unwrap(), r#"href="/projects" class="on""#);
}

#[test]
fn board_test_tasks_and_events_pages() {
    let w = Web::start(board());
    let main = w.main("/tasks");
    has(&main, "<h1>할 일</h1>");
    has(&main, r#"<div class="sheet tasks">"#);
    hasnt(&main, r#"class="grid"#);
    hasnt(&main, r#"class="tag"#);
    in_order(
        &main,
        &[
            r#"<div class="head"><h1>할 일</h1> <span class="c">남음 4</span></div>"#,
            r#"<section class="card task"><form class="add fields""#,
            // 때로 묶는다: 밀린 일 → 오늘. 프로젝트는 줄의 이름표다
            r#"</form><h3>밀린 일 <span class="c">1</span></h3>"#,
            &tick("carried", 20, "밀린 일", r#"<span class="badge">10/25부터</span>"#),
            r#"<h3>오늘 <span class="c">3</span></h3>"#,
            r#"data-id="12""#,
            r#"<span>API 붙이기&ensp;<span class="pj">engram</span></span>"#,
            r#"<span>막힌 일&ensp;<span class="pj">engram</span></span><span class="badge"><span class="state blocked">막힘</span></span>"#,
            r#"<span>가계부 &lt;script&gt;&ensp;<span class="pj">가계 부</span></span>"#,
            r#"<details id="done"><summary>완료 1</summary>"#,
            &tick("done", 14, "완료한 일", r#"<span class="badge">완료 21:05 | claude-code</span>"#),
            "</section>",
        ],
    );
    let main = w.main("/events");
    has(&main, "<h1>일정</h1>");
    assert_eq!(main.matches(r#"<div class="cell"#).count(), 42);
    has(&main, r#"<a class="cb now" href="/events">오늘</a>"#);
    assert!(w.seen().contains(&cal_now()), "{:?}", w.seen());
    hasnt(&main, "내일 >");
    hasnt(&main, r#"class="card"#);
    // 예전 /day/<날짜> 는 같은 날의 일간으로 넘어가고, 그 페이지의 변경 기록은 일간 오른쪽 열 끝에 접혀 있다
    assert_eq!(w.redirect("/day/2026-10-27", true), (302, "/?view=day&at=2026-10-27".to_owned()));
    let day = w.main(&format!("/?at={DAY27}"));
    in_order(
        &day,
        &[
            "<h1>10월 27일 화요일</h1>",
            r#"<section class="card task">"#,
            r#"<div class="stack side">"#,
            r#"<section class="card changes"><details id="changes"><summary>변경 기록"#,
        ],
    );
    hasnt(&day, r#"<section class="card journal">"#);
    hasnt(w.main(&format!("/?view=week&at={AT}")), r#"class="sheet""#);
    has(w.main("/search"), r#"class="sheet""#);
}

#[test]
fn board_test_refresh_is_script_not_meta() {
    let w = Web::start(board());
    for local in [true, false] {
        for path in PAGES {
            let body = inlined(&w.get_on(path, local).1);
            let scripts = between_all(&body, "<script>", "</script>");
            assert_eq!(scripts.len(), 1, "{path}");
            has(scripts[0], "setInterval(");
            has(scripts[0], "fetch(");
            hasnt(&body, r#"http-equiv="refresh""#);
        }
    }
}

#[test]
fn board_test_refresh_skips_input_and_keeps_details() {
    // 거래처, 저장소 묶음이 탭이 된 뒤(2026-11-09) /projects 의 접힌 칸은 보류와 완료·보관뿐이라 보류 하나를 둔다
    let paused = with(&listed_row(3, "멈춘 일", json!({})), json!({"status": "보류", "stage": "보류"}));
    let w = Web::start(board().set("/projects?all=1", json!([paused])));
    let body = inlined(&w.body("/"));
    let script = between(&body, "<script>", "</script>").unwrap();
    for word in ["document.hidden", "keydown", "defaultValue", "getSelection", "details[id]"] {
        has(script, word);
    }
    for path in ["/projects", "/bots"] {
        let main = w.main(path);
        assert!(main.contains("<details"), "{path}");
        assert_eq!(details_without_id(&main), 0, "{path}");
    }
}

#[test]
fn board_test_no_lumped_names() {
    let w = Web::start(board());
    for path in PAGES {
        assert!(!w.body(path).contains("남긴 말"), "{path}");
    }
}

#[test]
fn board_test_old_urls_still_work() {
    let w = Web::start(board());
    for local in [true, false] {
        for path in ["/project/2", "/inbox", "/status", "/status.json"] {
            assert_eq!(w.get_on(path, local).0, 200, "{path} {local}");
        }
        assert_eq!(w.redirect("/day/2026-10-26", local), (302, "/?view=day&at=2026-10-26".to_owned()), "{local}");
        assert_eq!(w.redirect("/project/%EA%B0%80%EA%B3%84%20%EB%B6%80", local), (302, "/project/2".to_owned()), "{local}");
        assert_eq!(w.redirect(&format!("/project/{NO_PROJECT}"), local), (302, "/inbox".to_owned()), "{local}");
        // 새 화면 주소(기본 주소를 새 화면에 두었다가 되돌린 뒤 남은 링크)
        assert_eq!(w.redirect("/items/7", local), (302, "/item/7".to_owned()), "{local}");
        assert_eq!(w.redirect("/now", local), (302, "/".to_owned()), "{local}");
        assert_eq!(w.get_on("/items/x", local).0, 404, "{local}");
        let (code, body) = w.get_on("/nope", local);
        assert_eq!(code, 404);
        has(&body, "없는 페이지예요");
    }
}

/// `<div class="bulk">(?:<button type="button"[^>]*>[^<]*</button>|<span class="dest">|</span>)*</div>` 를 지운다.
fn cut_bulk(s: &str) -> String {
    let a = r#"<div class="bulk">"#;
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(a) {
        let mut r = &rest[i + a.len()..];
        loop {
            if let Some(t) = r.strip_prefix(r#"<button type="button""#) {
                let Some(e) = t.find('>') else { break };
                let u = &t[e + 1..];
                let Some(v) = u[u.find('<').unwrap_or(u.len())..].strip_prefix("</button>") else { break };
                r = v;
            } else if let Some(t) = r.strip_prefix(r#"<span class="dest">"#).or_else(|| r.strip_prefix("</span>")) {
                r = t;
            } else {
                break;
            }
        }
        match r.strip_prefix("</div>") {
            Some(t) => {
                out.push_str(&rest[..i]);
                rest = t;
            }
            None => {
                out.push_str(&rest[..i + a.len()]);
                rest = &rest[i + a.len()..];
            }
        }
    }
    out + rest
}

/// 손님이 고칠 수 있는 자리(편집기 틀, 체크 단추, 일괄 단추, 남기기 양식, 지우기 묻기)를 뺀 글.
fn outside(body: &str) -> String {
    let word = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut s = cut_all(body, r#"<template id="editor">"#, "</template>");
    for cls in ["tick", "chk"] {
        s = cut_all_if(&s, &format!(r#"<button type="button" class="{cls}"#), "</button>", word);
    }
    // 아래 탭의 「찾기」(빠른 열기). 읽기만 하는 화면에서도 여는 단추다
    s = cut_all(&s, r#"<button type="button" class="gobtn""#, "</button>");
    s = cut_all(&s, r#"<div class="qseg""#, "</div>");
    // 노트 목록의 거르기 칸(GET). 읽기만 하는 화면에서도 거른다
    s = cut_all(&s, r#"<form class="nfilf fields" method="get""#, "</form>");
    s = cut_bulk(&s);
    for cls in ["log", "note", "evadd", "many", "pnew", "pedit"] {
        s = cut_all(&s, &format!(r#"<form class="{cls} fields""#), "</form>");
    }
    cut_all(&s, r#"<div class="wipe""#, r#"<div class="ask" hidden></div><p class="said" role="status"></p></div>"#)
}

#[test]
fn board_test_tailnet_pages_read_only() {
    let w = Web::start(board());
    has(w.body("/status"), r#"method="post""#);
    let mut paths: Vec<String> = PAGES.iter().map(|p| (*p).to_owned()).collect();
    paths.extend(view_pages());
    paths.push(format!("/?at={AT}"));
    for path in &paths {
        let (code, body) = w.get_on(path, false);
        assert_eq!(code, 200, "{path}");
        assert!(!body.contains(r#"method="post""#), "{path}");
        assert!(!body.contains("복원 점검</button>"), "{path}");
        assert!(!outside(&body).contains("<button"), "{path}: {}", outside(&body));
        assert_eq!(w.send(path, false, "POST", &[]).status, 403, "{path}");
    }
}

/// `re.search(r"<[^>]*\son[a-z]+\s*=|javascript:", body, re.I)`.
fn inline_script(body: &str) -> bool {
    if body.to_lowercase().contains("javascript:") {
        return true;
    }
    body.match_indices('<').any(|(i, _)| {
        let tag = &body[i + 1..];
        let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
        let cs: Vec<char> = tag.chars().collect();
        (0..cs.len()).any(|k| {
            if !cs[k].is_whitespace()
                || !cs.get(k + 1).is_some_and(|c| c.eq_ignore_ascii_case(&'o'))
                || !cs.get(k + 2).is_some_and(|c| c.eq_ignore_ascii_case(&'n'))
            {
                return false;
            }
            let mut j = k + 3;
            let start = j;
            while cs.get(j).is_some_and(char::is_ascii_alphabetic) {
                j += 1;
            }
            while j > start && cs.get(j).is_some_and(|c| c.is_whitespace()) {
                j += 1;
            }
            j > start && cs.get(j) == Some(&'=')
        })
    })
}

/// CSS·스크립트는 해시 주소의 파일로만 싣는다. 정책은 같은 출처만 열고, 페이지 안에는 인라인 스크립트·스타일이 없다.
/// 실은 파일은 모두 200 이고 오래 둔다(immutable). 페이지는 늘 no-store 다.
#[test]
fn board_test_html_runs_only_the_script_the_page_drew() {
    let w = Web::start(board());
    let mut paths: Vec<String> = PAGES.iter().map(|p| (*p).to_owned()).collect();
    paths.extend(view_pages());
    paths.push("/nope".into());
    for local in [true, false] {
        for path in &paths {
            let r = w.send(path, local, "GET", &[]);
            let (body, policy) = (r.text(), r.header("Content-Security-Policy").unwrap_or("").to_owned());
            assert_eq!(r.header("Cache-Control"), Some("no-store"), "{path}");
            let rules: HashMap<&str, &str> =
                policy.split(';').map(str::trim).filter(|x| !x.is_empty()).map(|x| x.split_once(' ').unwrap_or((x, ""))).collect();
            assert_eq!(rules.get("default-src"), Some(&"'self'"), "{path}");
            assert_eq!(rules.get("script-src"), Some(&"'self'"), "{path}");
            assert_eq!(rules.get("style-src"), Some(&"'self'"), "{path}");
            assert_eq!(rules.get("frame-ancestors"), Some(&"'none'"), "{path}");
            assert!(!policy.contains("unsafe") && !policy.contains("sha256-"), "{path}");
            // 머리의 움직임 글(motion.js)과 그 화면의 글
            assert_eq!(body.matches("<script").count(), 2, "{path}");
            assert_eq!(body.matches("<style").count(), 0, "{path}");
            let scripts = between_all(&body, r#"<script src=""#, r#""></script>"#);
            assert!(scripts.len() == 2 && scripts[0].starts_with("/a/motion."), "{path} {scripts:?}");
            has(
                between(&body, "<head>", "</head>").unwrap(),
                r##"<link rel="expect" href="#ready" blocking="render"><script src="/a/motion."##,
            );
            let sheets = between_all(&body, r#"<link rel="stylesheet" href=""#, r#"">"#);
            assert_eq!(sheets.len(), 1, "{path}");
            for file in sheets.iter().chain(&scripts) {
                assert!(file.starts_with("/a/"), "{path} {file}");
                let got = w.send(file, local, "GET", &[]);
                assert_eq!(got.status, 200, "{path} {file}");
                assert_eq!(got.header("Cache-Control"), Some("private, max-age=31536000, immutable"), "{file}");
            }
            assert!(!inline_script(&body), "{path}");
        }
    }
}

#[test]
fn board_test_status_shows_missing_vectors() {
    for (missing, line) in [(json!(3), Some("준비 안 된 글 3개")), (json!(0), None), (Value::Null, None)] {
        let w = Web::with(board(), Opts { status: with(&status(), json!({"embed_missing": missing})), ..Opts::default() });
        let body = w.body("/status");
        hasnt(&body, "hpill ok");
        match line {
            Some(l) => has(&body, l),
            None => hasnt(&body, "준비 안 된 글"),
        }
    }
    let work = Tmp::new("board-status");
    let ready = work.join("pg_isready");
    std::fs::write(&ready, "#!/bin/sh\nexit 0\n").unwrap();
    common::executable(&ready);
    let made = Dt::now_kst().fmt("%Y-%m-%dT%H:%M:%S+09:00");
    std::fs::write(work.join("last-dump-engram_board_test.json"), json!({"created_at_kst": made}).to_string()).unwrap();
    // 복원 연습을 한 달 넘게 안 하면 "주의" 가 되므로, 방금 통과한 줄을 둔다
    let pass = Dt::now_kst().fmt("%Y-%m-%d %H:%M:%S");
    std::fs::write(work.join("restore-drill.log"), format!("{pass} KST db=engram_board_test 통과 tables=1 rows=1\n")).unwrap();
    let w = Web::start(Routes::default().set("/health", json!({"ok": true, "writable": true, "embed_missing": 3})));
    let dir = work.path().to_string_lossy();
    let raw = json!({"engram_url": w.api, "db": {"name": "engram_board_test", "port": 1, "pg_bin": dir},
                     "paths": {"state_dir": dir, "log_dir": dir}});
    let conf = work.join("engram.toml");
    let Some(toml::Value::Table(raw)) = to_toml(&raw) else { unreachable!() };
    std::fs::write(&conf, raw.to_string()).unwrap();
    let s = Calls::new().ok("ops.status", json!([conf.to_string_lossy()]));
    assert_eq!((&s["overall"], &s["embed_missing"]), (&json!("정상"), &json!(3)));
}

// ======== Notes ========

/// 회고만 일간 카드로 보인다.
fn no_retro_day(r: Routes) -> Routes {
    let t = today();
    let kept: Vec<Value> =
        t["notes"].as_array().unwrap().iter().filter(|n| !n["tags"].as_array().unwrap().contains(&json!("회고"))).cloned().collect();
    r.set("/day?date=2026-10-27", with(&t, json!({"notes": kept})))
}

fn many_tags() -> Value {
    let mut tags: Vec<Value> = (0..30).map(|n| json!({"tag": format!("tag{n}"), "n": 100 - n})).collect();
    tags.push(json!({"tag": "rare", "n": 2}));
    Value::Array(tags)
}

fn first_note() -> Value {
    json!([notes()["items"][0]])
}

#[test]
fn notes_test_notes_page_chips_and_form() {
    let w = Web::start(board());
    let (code, body) = w.get("/notes");
    assert_eq!(code, 200);
    let main = main_of(&body);
    in_order(
        &main,
        &[
            r#"<a class="chip on" href="/notes">전체 1</a>"#,
            ">메모 0</a>",
            ">지식 1</a>",
            &format!(r#"href="/notes?tag={TRIAGE}">확인필요 1</a>"#),
        ],
    );
    has(&main, r#"<form method="get" action="/notes">"#);
    has(&main, r#"<input type="search" name="q""#);
    has(&main, r#"href="/item/42?in=all""#);
    let w = Web::start(board().set("/items?kind=note&limit=50", no_notes()));
    has(w.main("/notes"), "노트가 아직 없어요");
}

#[test]
fn notes_test_notes_page_leaves_reflections_out() {
    let w = Web::start(board());
    let main = w.main("/notes");
    hasnt(&main, format!(r#"href="/notes?tag={RETRO}""#));
    hasnt(&main, r#"data-tag="회고""#);
}

/// 「끊긴 링크」 칸의 html(`/notes/broken`). 목록은 그 칸 자리만 두고 기다리지 않는다.
fn broken_html(w: &Web) -> String {
    let (code, body) = w.get("/notes/broken");
    assert_eq!(code, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    v["html"].as_str().unwrap().to_owned()
}

#[test]
fn notes_test_notes_page_shows_dangling_and_still_lists_when_it_fails() {
    let rows = json!([{"name": "없는이름", "n": 1, "items": [{"id": 7, "title": "부르는 글"}]}]);
    let ok = Web::start(board().set("/dangling?limit=100", rows).set("/section_refs", json!({"refs": [], "targets": []})));
    std::fs::create_dir_all(ok.opens().parent().unwrap()).unwrap();
    let (code, body) = ok.get("/notes");
    assert_eq!(code, 200);
    let main = main_of(&body);
    has(&main, r#"<span data-part="/notes/broken" hidden></span>"#);
    hasnt(&main, "없는이름");
    has(&main, r#"href="/item/42?in=all""#);
    assert!(
        !ok.seen().iter().any(|p| p.starts_with("/dangling") || p.starts_with("/section_refs")),
        "목록은 두 읽기를 기다리지 않는다 {:?}",
        ok.seen()
    );
    let html = broken_html(&ok);
    has(&html, r#"<details class="dangle">"#);
    has(&html, "없는이름");
    // 전체 목록을 그릴 때마다 그날 줄(날짜, 그린 수, 0.8초 넘은 수, 끊긴 링크 수)을 고친다. 끊긴 링크 수는 따로 읽은 칸이 고친다
    ok.get("/notes");
    let line = ok.notes_days();
    let f: Vec<&str> = line.trim_end().split('\t').collect();
    assert!(line.lines().count() == 1 && f.len() == 4 && f[1] == "2" && f[3] == "1", "{line:?}");
    let bad = Web::start(board().fail("/dangling?limit=100", 500, json!({"error": "boom"})));
    let state = bad.opens().parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("notes-days.tsv"), "2000-01-01\t5\t0\t24\n").unwrap();
    let (code, body) = bad.get("/notes");
    assert_eq!(code, 200);
    let main = main_of(&body);
    hasnt(&main, "끊긴");
    has(&main, r#"href="/item/42?in=all""#);
    assert_eq!(broken_html(&bad), "", "못 읽으면 칸이 빠진다");
    let line = bad.notes_days();
    let today: Vec<&str> = line.lines().last().unwrap().split('\t').collect();
    assert!(
        line.lines().count() == 2 && today[1] == "1" && today[3] == "24",
        "끊긴 링크를 못 읽은 날은 앞날 수를 잇는다(0 으로 남기지 않는다) {line:?}"
    );
}

#[test]
fn notes_test_notes_page_shows_dangling_sections_and_still_lists_when_it_fails() {
    let got = json!({
        "refs": [
            {"id": 7, "title": "부르는 글", "ref": "대상#<b>없는 절</b>", "target": 5},
            {"id": 7, "title": "부르는 글", "ref": "대상#있는 절", "target": 5}
        ],
        "targets": [{"id": 5, "title": "대상", "kind": "note", "body_pages": ["## 있는 절"]}]
    });
    let ok = Web::start(board().set("/section_refs", got));
    let html = broken_html(&ok);
    has(&html, r#"<details class="dangle"><summary class="chip">끊긴 링크 1</summary>"#);
    has(&html, r#"<a href="/item/5">대상#&lt;b&gt;없는 절&lt;/b&gt;</a>"#);
    hasnt(&html, "대상#있는 절");
    hasnt(&html, "<b>없는");
    let bad = Web::start(board().fail("/section_refs", 500, json!({"error": "boom"})));
    let (code, body) = bad.get("/notes");
    assert_eq!(code, 200);
    has(main_of(&body), r#"href="/item/42?in=all""#);
    hasnt(broken_html(&bad), "dangle");
}

#[test]
fn notes_test_narrowed_notes_skip_the_dangling_reads() {
    let rows = json!([{"name": "없는이름", "n": 1, "items": [{"id": 7, "title": "부르는 글"}]}]);
    let api = board().set("/dangling?limit=100", rows);
    let api = api.set("/items?kind=note&tag=x&limit=50", notes()).set("/items?kind=note&q=x&limit=50", notes());
    let w = Web::start(api);
    for path in ["/notes?tag=x", "/notes?q=x"] {
        let (code, body) = w.get(path);
        assert_eq!(code, 200, "{path}");
        hasnt(main_of(&body), "dangle");
    }
    let seen = w.seen();
    assert!(!seen.iter().any(|p| p.starts_with("/dangling") || p.starts_with("/section_refs")), "{seen:?}");
    has(w.main("/notes"), r#"data-part="/notes/broken""#);
    w.get("/notes/broken");
    let seen = w.seen();
    assert!(seen.iter().any(|p| p.starts_with("/dangling")) && seen.iter().any(|p| p.starts_with("/section_refs")), "{seen:?}");
}

#[test]
fn notes_test_note_lists_have_no_mark() {
    let w = Web::start(board().set(format!("/items?kind=note&tag={RETRO}&limit=200"), notes()));
    for path in ["/notes", "/retro"] {
        assert!(!w.main(path).contains(r#"<li class="note""#), "{path}");
    }
}

#[test]
fn notes_test_reflections_have_their_own_page() {
    let w = Web::start(board().set(format!("/items?kind=note&tag={RETRO}&limit=200"), notes()));
    let (code, body) = w.get("/retro");
    assert_eq!(code, 200);
    let main = main_of(&body);
    has(&main, "<h1>회고</h1>");
    has(&main, r#"href="/item/42""#);
    has(&main, r#"data-tag="회고" aria-pressed="true""#);
    hasnt(&main, r#"data-tag="메모""#);
    has(&main, r#"placeholder="회고 남기기"#);
    has(&body, format!(r#"<a href="/retro" class="on" aria-current="page">{}회고</a>"#, nav_icon("/retro")));
    let w = Web::start(board().set(format!("/items?kind=note&tag={RETRO}&limit=200"), no_notes()));
    has(w.main("/retro"), "회고가 아직 없어요");
}

#[test]
fn notes_test_notes_page_folds_tags_beyond_the_top() {
    let w = Web::start(board().set("/items?kind=note&limit=50", with(&notes(), json!({"tags": many_tags()}))));
    let main = w.main("/notes");
    let (top, more) = main.split_once("<details").unwrap();
    has(top, ">tag11 89</a>");
    hasnt(top, ">tag12 88</a>");
    has(more, ">tag12 88</a>");
    has(more, "태그 더보기 18");
    hasnt(&main, "rare");
}

#[test]
fn notes_test_notes_page_keeps_the_picked_rare_tag_visible() {
    let w = Web::start(board().set("/items?kind=note&tag=rare&limit=50", with(&notes(), json!({"tags": many_tags()}))));
    let main = w.main("/notes?tag=rare");
    has(main.split("<details").next().unwrap(), r#"<a class="chip on" href="/notes">rare 2</a>"#); // 켠 칩을 누르면 끈다
}

/// 노트 880개가 한 번에 다 나오면 폰에서 몇만 px 가 된다. 50개씩 끊고 「더 보기」로 50개씩 더 연다(쿼리 `n`).
#[test]
fn notes_test_notes_page_pages_by_fifty() {
    let rows = |n: i64| -> Vec<Value> { (0..n).map(|i| note_row(100 + i, &format!("노트 {i}"), json!(["메모"]), "")).collect() };
    let w = Web::start(
        board()
            .set("/items?kind=note&limit=50", with(&notes(), json!({"total": 880, "items": rows(50)})))
            .set("/items?kind=note&limit=100", with(&notes(), json!({"total": 880, "items": rows(100)}))),
    );
    let main = w.main("/notes");
    has(&main, r#"<a class="chip" href="/notes?n=100">50개 더보기</a>"#);
    has(&main, "50/880개 표시");
    let more = w.main("/notes?n=100");
    has(&more, r#"href="/notes?n=150""#);
    assert!(w.seen().iter().any(|p| p == "/items?kind=note&limit=100"));
    // 모르는 값·너무 작은 값은 처음 쪽
    hasnt(w.main("/notes?n=abc"), "n=100\"><");
}

#[test]
fn notes_test_notes_page_more_keeps_the_filter_and_stops_at_the_cap() {
    let rows = |n: i64| -> Vec<Value> { (0..n).map(|i| note_row(100 + i, &format!("노트 {i}"), json!(["메모"]), "")).collect() };
    let at = |n: i64, total: i64| with(&notes(), json!({"total": total, "items": rows(n)}));
    let tag = "/items?kind=note&tag=%EB%A9%94%EB%AA%A8";
    let w = Web::start(
        board()
            .set(format!("{tag}&limit=50"), at(50, 1200))
            .set(format!("{tag}&limit=200"), at(200, 1200))
            .set(format!("{tag}&limit=200&offset=200"), at(200, 1200))
            .set(format!("{tag}&limit=50&offset=200"), at(50, 1200))
            .set(format!("{tag}&limit=200&offset=400"), at(200, 1200))
            .set(format!("{tag}&limit=200&offset=600"), at(200, 1200))
            .set(format!("{tag}&limit=200&offset=800"), at(200, 1200)),
    );
    has(w.main("/notes?tag=%EB%A9%94%EB%AA%A8"), r#"href="/notes?tag=%EB%A9%94%EB%AA%A8&amp;n=100""#);
    // 200개를 넘기면 offset 으로 이어 받아 한 목록으로 합친다(옛 상한 200 에서 막히지 않는다)
    let more = w.main("/notes?tag=%EB%A9%94%EB%AA%A8&n=250");
    has(&more, "250/1200개 표시");
    has(&more, r#"href="/notes?tag=%EB%A9%94%EB%AA%A8&amp;n=300""#);
    assert!(w.seen().iter().any(|p| p == &format!("{tag}&limit=50&offset=200")));
    // 화면의 끝(1000)에서는 링크 대신 좁혀 보라는 말
    let capped = w.main("/notes?tag=%EB%A9%94%EB%AA%A8&n=1000");
    hasnt(&capped, "더보기</a>");
    has(&capped, "1000/1200개 표시");
    has(&capped, "나머지는 검색해서 찾아 주세요");
}

#[test]
fn notes_test_notes_page_stops_fetching_when_a_chunk_comes_back_short() {
    let rows = |from: i64, n: i64| -> Vec<Value> {
        (from..from + n).map(|i| note_row(100 + i, &format!("노트 {i}번"), json!([]), "")).collect()
    };
    let at = |from: i64, n: i64| with(&notes(), json!({"total": 230, "items": rows(from, n)}));
    let base = "/items?kind=note";
    // 이어 받는 길은 offset=200 하나만 둔다. 더 부르면 가짜 API 에 없는 길이라 화면이 깨진다.
    let w = Web::start(board().set(format!("{base}&limit=200"), at(0, 200)).set(format!("{base}&limit=200&offset=200"), at(200, 30)));
    let exact = w.main("/notes?n=200");
    has(&exact, "200/230개 표시");
    assert!(!w.seen().iter().any(|p| p.contains("offset")), "딱 200개는 한 번에 받는다: {:?}", w.seen());
    w.clear();
    let all = w.main("/notes?n=1000");
    // 다 보였으면 더 보기도, 몇 개 보임도 없다
    hasnt(&all, "더보기</a>");
    hasnt(&all, "개 표시");
    // 두 쪽이 한 목록으로 이어지고 겹치지 않는다
    for title in ["노트 0번", "노트 199번", "노트 200번", "노트 229번"] {
        assert_eq!(all.matches(&format!(">{title}<")).count(), 1, "{title}");
    }
    let asked: Vec<String> = w.seen().into_iter().filter(|p| p.starts_with(base)).collect();
    assert_eq!(asked, [format!("{base}&limit=200"), format!("{base}&limit=200&offset=200")], "모자란 쪽을 받으면 더 부르지 않는다");
}

/// 정렬(2026-12-20): `?sort=` 를 API 에 그대로 넘기고, 거르는 링크와 「더 보기」 가 고른 정렬을 들고 다닌다. 기본과 모르는 값은 싣지 않는다.
/// 날짜는 올해가 아니면 연도를 붙이고, 정렬에 쓴 값(연결 수, 고친 날)을 줄에 같이 적는다.
#[test]
fn notes_test_notes_page_sorts_and_shows_what_it_sorted_by() {
    let row =
        |id: i64, title: &str, day: &str, more: Value| with(&with(&note_row(id, title, json!(["메모"]), ""), json!({"day": day})), more);
    let tags = json!([{"tag": "메모", "n": 60}]);
    let by_links = json!({"total": 60, "tags": tags, "items": [row(1, "허브", "2025-03-04", json!({"links": 12})), row(2, "잎", "2026-10-27", json!({"links": 0}))]});
    let by_edit =
        json!({"total": 1, "tags": tags, "items": [row(3, "고친 글", "2026-10-27", json!({"edited_at": "2025-12-31T23:10:00+09:00"}))]});
    let w = Web::start(
        board()
            .set("/items?kind=note&sort=links&limit=50", by_links)
            .set("/items?kind=note&tag=%EB%A9%94%EB%AA%A8&sort=edited&limit=50", by_edit)
            .set("/items?kind=note&q=%EC%9E%8E&limit=50", with(&notes(), json!({"total": 1, "items": first_note()}))),
    );
    w.clock(Some("2026-12-20T09:00:00+09:00"));
    let main = w.main("/notes?sort=links");
    has(&main, r#"<details class="nsort"><summary class="chip">정렬: 연결 많은 순</summary>"#);
    has(&main, r#"<a class="chip" data-sort="" href="/notes">만든 순</a>"#);
    has(&main, r#"<a class="chip on" data-sort="links" href="/notes?sort=links">연결 많은 순</a>"#);
    has(&main, r#"<a class="chip" href="/notes?tag=%EB%A9%94%EB%AA%A8&amp;sort=links">메모 60</a>"#);
    has(&main, r#"href="/notes?sort=links&amp;n=52">50개 더보기"#);
    has(&main, r#"<span class="badge">2025/3/4 | mybot | 연결 12</span>"#);
    has(&main, r#"<span class="badge">10/27 | mybot | 연결 0</span>"#);
    let edited = w.main("/notes?tag=%EB%A9%94%EB%AA%A8&sort=edited");
    has(&edited, r#"<span class="badge">10/27 | mybot | 수정 2025/12/31</span>"#);
    has(&edited, r#"<a class="chip on" data-sort="edited" href="/notes?tag=%EB%A9%94%EB%AA%A8&amp;sort=edited">최근 수정순</a>"#);
    // 기본과 모르는 값은 API 에 싣지 않는다. 찾을 때 기본은 잘 맞는 순서고, 새로 찾는 칸은 정렬을 들고 가지 않는다
    w.clear();
    let plain = w.main("/notes?sort=made");
    has(&plain, r#"<summary class="chip">정렬: 만든 순</summary>"#);
    w.main("/notes?sort=zzz");
    assert!(w.seen().iter().all(|p| !p.contains("sort=")), "{:?}", w.seen());
    let found = w.main("/notes?q=%EC%9E%8E");
    has(&found, r#"<a class="chip on" data-sort="" href="/notes?q=%EC%9E%8E">관련 순</a>"#);
    for page in [&main, &found] {
        hasnt(page, r#"name="sort""#);
    }
}

/// 쓴 사람과 거르기(2026-12-20, 노트 0-2): 기본은 내 글(`by=<소유자>`), 「봇 글」 은 `not_by`, 「전체」 는 거르지 않는다.
/// 거르기(영역·프로젝트·틀·기간)는 API 에 그대로 넘기고, 태그·정렬·찾기·더 보기 링크가 들고 다닌다. 모양이 틀린 값은 버린다.
#[test]
fn notes_test_notes_page_narrows_by_who_area_project_type_and_days() {
    let one = || with(&notes(), json!({"total": 120, "tags": [{"tag": "메모", "n": 60}], "items": first_note()}));
    let narrowed = "/items?kind=note&tag=%EB%A9%94%EB%AA%A8&q=%EC%9E%8E&sort=title&not_by=user&area=21&project=1&type=%EC%96%91%EC%8B%9D&from=2026-12-01&to=2026-12-10&limit=100";
    let api = board()
        .set("/items?kind=note&by=user&limit=50", one())
        .set("/items?kind=note&not_by=user&limit=50", one())
        .set(narrowed, one())
        .set("/items?kind=note&by=user&project=999&limit=50", no_notes())
        .set("/projects?subkind=area", json!([sub(20, "큰 영역", "area"), with(&sub(21, "작은 영역", "area"), json!({"parent_id": 20}))]))
        .set(
            "/types",
            json!([{"name": "양식", "kind": "note"}, {"name": "원고 글", "kind": "note"}, {"name": "project", "kind": "project"}]),
        );
    let w = Web::with(api.clone(), opts_owner("user"));
    let mine = w.main("/notes");
    has(
        &mine,
        r#"<details class="nwho"><summary class="chip">쓴 사람: 내 글</summary><div class="nsorts"><a class="chip on" href="/notes">내 글</a><a class="chip" href="/notes?who=bot">봇 글</a><a class="chip" href="/notes?who=all">전체</a></div></details>"#,
    );
    has(
        &mine,
        r#"<details class="nfil" id="nfil"><summary class="chip">필터</summary><form class="nfilf fields" method="get" action="/notes"><label>영역 <select name="area"><option value="">전체</option><option value="20">큰 영역</option><option value="21">큰 영역 &gt; 작은 영역</option></select></label>"#,
    );
    has(&mine, r#"<label>양식 <select name="type"><option value="">전체</option><option value="양식">양식</option></select></label>"#);
    hasnt(&mine, "지우기</a>");
    // 기본 화면만 끊긴 링크 칸을 둔다(화면이 /notes/broken 으로 따로 읽는다)
    has(&mine, r#"data-part="/notes/broken""#);
    w.clear();
    let bots = w.main("/notes?who=bot");
    has(&bots, r#"<summary class="chip">쓴 사람: 봇 글</summary>"#);
    has(&bots, r#"<a class="chip" href="/notes?tag=%EB%A9%94%EB%AA%A8&amp;who=bot">메모 60</a>"#);
    has(&bots, r#"<a class="chip" data-sort="title" href="/notes?sort=title&amp;who=bot">제목순</a>"#);
    has(&bots, r#"href="/notes?who=bot&amp;n=51">50개 더보기"#);
    has(&bots, r#"aria-label="노트 검색"><input type="hidden" name="who" value="bot"></form>"#);
    has(w.main("/notes?who=all"), r#"<summary class="chip">쓴 사람: 전체</summary>"#);
    let seen = w.seen();
    assert!(
        seen.iter().any(|p| p == "/items?kind=note&not_by=user&limit=50") && seen.iter().any(|p| p == "/items?kind=note&limit=50"),
        "{seen:?}"
    );
    assert!(!seen.iter().any(|p| p.starts_with("/dangling")), "{seen:?}");
    // 거르기는 API 에 그대로 가고(뒤집힌 기간은 바꿔서), 링크와 두 양식이 들고 다닌다
    let page = w.main("/notes?tag=%EB%A9%94%EB%AA%A8&q=%EC%9E%8E&sort=title&who=bot&area=21&project=1&type=%EC%96%91%EC%8B%9D&from=2026-12-10&to=2026-12-01&n=100");
    assert!(w.seen().iter().any(|p| p == narrowed), "{:?}", w.seen());
    let look = "who=bot&amp;area=21&amp;project=1&amp;type=%EC%96%91%EC%8B%9D&amp;from=2026-12-01&amp;to=2026-12-10";
    has(&page, format!(r#"<a class="chip on" href="/notes?q=%EC%9E%8E&amp;sort=title&amp;{look}">메모 60</a>"#));
    has(&page, format!(r#"href="/notes?tag=%EB%A9%94%EB%AA%A8&amp;q=%EC%9E%8E&amp;sort=title&amp;{look}&amp;n=51">50개 더보기"#));
    has(
        &page,
        r#"<a class="chip" href="/notes?tag=%EB%A9%94%EB%AA%A8&amp;q=%EC%9E%8E&amp;sort=title&amp;area=21&amp;project=1&amp;type=%EC%96%91%EC%8B%9D&amp;from=2026-12-01&amp;to=2026-12-10">내 글</a>"#,
    );
    // 노트 링크는 그 목록의 조건을 값마다 `in=이름:값` 으로 싣는다(노트 1-2). 줄 수(`n`)는 싣지 않는다. 조건 없는 기본 목록은 `in=all` 이다(노트 1-4: `in` 이 없으면 그 노트가 사는 곳의 목록이라 갈라 둔다)
    has(&mine, r#"<a href="/item/42?in=all">회고</a>"#);
    hasnt(&mine, "in=who");
    has(&bots, r#"<a href="/item/42?in=who%3Abot">회고</a>"#);
    has(
        &page,
        r#"<a href="/item/42?in=tag%3A%EB%A9%94%EB%AA%A8&amp;in=q%3A%EC%9E%8E&amp;in=sort%3Atitle&amp;in=who%3Abot&amp;in=area%3A21&amp;in=project%3A1&amp;in=type%3A%EC%96%91%EC%8B%9D&amp;in=from%3A2026-12-01&amp;in=to%3A2026-12-10">회고</a>"#,
    );
    has(
        &page,
        r#"<summary class="chip">필터 5</summary><form class="nfilf fields" method="get" action="/notes"><input type="hidden" name="tag" value="메모"><input type="hidden" name="q" value="잎"><input type="hidden" name="who" value="bot"><label>영역 "#,
    );
    for picked in [
        r#"<option value="21" selected>큰 영역 &gt; 작은 영역</option>"#,
        r#"<option value="1" selected>engram</option>"#,
        r#"<option value="양식" selected>양식</option>"#,
        r#"name="from" value="2026-12-01""#,
        r#"name="to" value="2026-12-10""#,
        r#"<a class="chip" href="/notes?tag=%EB%A9%94%EB%AA%A8&amp;q=%EC%9E%8E&amp;sort=title&amp;who=bot">지우기</a>"#,
        r#"<input type="hidden" name="tag" value="메모"><input type="hidden" name="who" value="bot"><input type="hidden" name="area" value="21">"#,
    ] {
        has(&page, picked);
    }
    // 모양이 틀린 값은 버린다. 고를 것에 없는 값(끝난 프로젝트)은 그대로 한 줄 더해 골라 둔다
    w.clear();
    let odd = w.main("/notes?who=zzz&area=abc&project=1x&type=&from=2026-13-01&to=x");
    has(&odd, r#"<summary class="chip">쓴 사람: 내 글</summary>"#);
    has(&odd, r#"<summary class="chip">필터</summary>"#);
    assert!(w.seen().iter().any(|p| p == "/items?kind=note&by=user&limit=50"), "{:?}", w.seen());
    let gone = w.main("/notes?project=999");
    has(&gone, r#"<option value="999" selected>999</option>"#);
    has(&gone, "일치하는 노트가 없어요");
    // 소유자 이름표가 없는 설정은 가를 수 없다: 쓴 사람 칩이 없고 거르지 않는다
    let w = Web::start(api);
    let any = w.main("/notes?who=bot");
    hasnt(&any, "쓴 사람");
    has(&any, r#"<summary class="chip">필터</summary>"#);
    assert!(w.seen().iter().any(|p| p == "/items?kind=note&limit=50"), "{:?}", w.seen());
}

#[test]
fn notes_test_notes_page_picks_several_tags() {
    let tags = json!([{"tag": "tag0", "n": 9}, {"tag": "tag1", "n": 5}, {"tag": "tag2", "n": 3}]);
    let want = "/items?kind=note&tag=tag0&tag=tag1&limit=50";
    let w = Web::start(board().set(want, with(&notes(), json!({"total": 1, "items": first_note(), "tags": tags}))));
    let (code, body) = w.get("/notes?tag=tag0&tag=tag1");
    assert_eq!(code, 200);
    assert!(w.seen().iter().any(|p| p == want));
    let main = main_of(&body);
    has(&main, r#"<a class="chip on" href="/notes?tag=tag1">tag0 9</a>"#); // 켠 칩을 누르면 끈다
    has(&main, r#"<a class="chip on" href="/notes?tag=tag0">tag1 5</a>"#);
    has(&main, r#"<a class="chip" href="/notes?tag=tag0&amp;tag=tag1&amp;tag=tag2">tag2 3</a>"#); // 끈 칩을 누르면 더한다
    has(&main, r#"<input type="hidden" name="tag" value="tag0"><input type="hidden" name="tag" value="tag1">"#);
    hasnt(&main, ">회고 0</a>"); // 좁히는 중에는 빈 칩을 내지 않는다
}

/// 노트 목록과 찾기의 미리보기는 글자만 보인다(2026-11-09). 노트 화면처럼 `[[#7]]` 은 `#7`, `[[가|보임]]` 은 `보임`.
/// 봇 노트는 제목이 본문 첫 줄을 자른 것이라(`…머지 가능....`) 미리보기가 제목을 되풀이했다. 겹치는 앞부분을 뗀다.
#[test]
fn notes_test_excerpt_plain_and_not_repeating_title() {
    let rows = json!([
        note_row(51, "링크만", json!(["작업일지"]), "[[#3437]]"),
        note_row(52, "별칭", json!(["메모"]), "[[가|보임]] 뒤"),
        note_row(53, "긴 제목 머지 가능....", json!(["작업일지"]), "긴 제목 머지 가능. 남은 것: 머지"),
        note_row(54, "메모", json!(["메모"]), "메모장 정리"),
        note_row(55, "같은 줄", json!(["메모"]), "같은 줄"),
        note_row(56, "page.css ....", json!(["작업일지"]), "page.css .week 규칙"), // 잘린 자리 앞 마침표는 본문 글자다
        note_row(57, "고친 곳 page.css...", json!(["작업일지"]), "고친 곳 page.css .week 규칙"), // 뗀 뒤 첫 마침표도 본문이다
        // 마크다운 표기는 떼고 글자만 보인다(2026-12-03)
        note_row(58, "제목 줄", json!(["메모"]), "## 흐름"),
        note_row(59, "할 일 줄", json!(["메모"]), "- [ ] 책 하나"),
        note_row(60, "표 줄", json!(["메모"]), "| 이름 | 값 |"),
        note_row(61, "줄 안 표기", json!(["메모"]), "> **중요** `코드` [글](https://e.test/a) ~~옛것~~"),
        note_row(62, "코드 울타리", json!(["메모"]), "```rust"),
        note_row(63, "회의 메모", json!(["메모"]), "# 회의 메모"),
    ]);
    let found = Value::Array(rows.as_array().unwrap().iter().map(|r| with(r, json!({"kind": "note"}))).collect());
    let w = Web::start(
        board()
            .set("/items?kind=note&limit=50", with(&notes(), json!({"items": rows})))
            .set(format!("/items?kind=all&q={WORD}&limit=51"), found),
    );
    for path in ["/notes".to_owned(), format!("/search?q={WORD}")] {
        let main = w.main(&path);
        let ex = |id: i64| {
            let s = &main[main.find(&format!(r#"href="/item/{id}{}""#, if path == "/notes" { "?in=all" } else { "" })).unwrap()..];
            s[..s.find("</li>").unwrap()].to_owned()
        };
        has(ex(51), r#"<span class="ex">#3437</span>"#);
        has(ex(52), r#"<span class="ex">보임 뒤</span>"#);
        has(ex(53), r#"<span class="ex">남은 것: 머지</span>"#);
        has(ex(54), r#"<span class="ex">메모장 정리</span>"#); // 낱말 중간에서는 떼지 않는다
        hasnt(ex(55), r#"class="ex""#); // 제목과 같으면 미리보기가 없다
        has(ex(56), r#"<span class="ex">page.css .week 규칙</span>"#); // 말줄임표만 떼고 비교한다
        has(ex(57), r#"<span class="ex">.week 규칙</span>"#);
        has(ex(58), r#"<span class="ex">흐름</span>"#);
        has(ex(59), r#"<span class="ex">책 하나</span>"#);
        has(ex(60), r#"<span class="ex">이름 | 값</span>"#);
        has(ex(61), r#"<span class="ex">중요 코드 글 옛것</span>"#);
        hasnt(ex(62), r#"class="ex""#); // 코드 울타리 줄은 미리보기가 없다
        hasnt(ex(63), r#"class="ex""#); // 표기를 떼면 제목과 같다
    }
}

#[test]
fn notes_test_tags_page_lists_tags_aliases_and_undo() {
    let data = json!({"tags": [{"tag": "메모", "n": 9, "notes": 9, "tasks": 0, "events": 0, "protected": true},
                               {"tag": "카페", "n": 1, "notes": 1, "tasks": 0, "events": 0, "protected": false}],
                      "aliases": [{"alias": "까페", "tag": "카페"}],
                      "ops": [{"id": 3, "op": "merge", "tags": ["까페"], "target": "카페", "actor": "user", "created_at": "2026-11-06T12:00:00+09:00",
                               "undone_at": null, "n": 2}]});
    let only = with(&data, json!({"tags": [data["tags"][1]]}));
    let w = Web::start(board().set("/tags", data).set("/tags?max=1", only));
    let (code, body) = w.get("/tags");
    assert_eq!(code, 200);
    let main = main_of(&body);
    has(&main, r#"<input type="checkbox" name="t" value="카페">"#);
    has(&main, r#"data-tag-undo="3""#);
    has(&main, "까페 -> 카페");
    has(&main, "보호");
    has(&main, r#"href="/tags?max=1""#);
    hasnt(w.main("/tags?max=1"), r#"value="메모""#);
    // 태그를 고르는 동안 1분 새로 고침이 고른 칸을 지우면 안 된다
    let body = inlined(&body);
    hasnt(&body, "setInterval(");
    has(&body, "tagGo");
}

#[test]
fn notes_test_notes_query_passes_through() {
    let want = format!("/items?kind=note&tag={TRIAGE}&q=%EC%97%94%EA%B7%B8%EB%9E%A8&limit=50");
    let w = Web::start(board().set(want.clone(), with(&notes(), json!({"total": 1, "items": first_note()}))));
    let (code, body) = w.get(&format!("/notes?tag={TRIAGE}&q=%EC%97%94%EA%B7%B8%EB%9E%A8"));
    assert_eq!(code, 200);
    assert!(w.seen().contains(&want));
    let main = main_of(&body);
    has(&main, r#"value="엔그램""#);
    has(&main, r#"<input type="hidden" name="tag" value="확인필요">"#);
    has(&main, r#"<a class="chip on" href="/notes?q=%EC%97%94%EA%B7%B8%EB%9E%A8">확인필요 1</a>"#); // 켠 칩을 끄면 검색은 남는다
}

fn item_routes() -> Routes {
    let page = |n: i64, body: &str| with(&said(), json!({"project_id": null, "body": body, "body_parts": 3, "body_part": n}));
    board()
        .set("/item?id=42", page(1, &"가".repeat(8000)))
        .set("/item?id=42&part=2", page(2, &"나".repeat(8000)))
        .set("/item?id=42&part=3", page(3, "끝 쪽"))
        .set("/item?id=2", with(&item(2, "가계 부", json!({"kind": "project"})), json!({"project_id": null})))
        .set("/links?id=2", no_links())
}

/// 쪽으로 나뉜 노트는 쪽을 모두 읽어 이어 붙인다. 쓰는 칸에 본문 전체가 들어가 화면에서 고친다(2026-11-22).
/// 쪽을 정해 열면 그 쪽만 보인다.
#[test]
fn notes_test_item_page_full_text_and_parts() {
    let w = Web::start(item_routes());
    let (code, body) = w.get("/item/42");
    assert_eq!(code, 200);
    let main = main_of(&body);
    let whole = format!("{}{}끝 쪽", "가".repeat(8000), "나".repeat(8000));
    has(
        &main,
        format!(
            r#"<textarea name="body" rows="16" maxlength="40000" placeholder="여기에 쓰기 시작 | [[ 로 연결 | / 로 명령" hidden>{nl}{whole}</textarea>"#,
            nl = '\n'
        ),
    );
    hasnt(&main, "1/3쪽");
    hasnt(&main, "part=2");
    hasnt(&main, "화면에서는 수정할 수 없어요");
    assert!(w.seen().contains(&"/item?id=42&part=3".to_owned()));
    let main = w.main("/item/42?part=3");
    has(&main, "3/3쪽");
    has(&main, "끝 쪽");
    hasnt(&main, "part=4");
    assert_eq!(w.redirect("/item/2", true), (302, "/project/2".to_owned()));
    assert_eq!(w.get("/item/x").0, 404);
}

/// 이어 붙이면 4만 자를 넘는 노트(6쪽 이상)와, 쪽을 읽는 사이 판이 바뀐 노트는 예전처럼 쪽을 나눠 보이고 고치지 않는다.
#[test]
fn notes_test_long_note_stays_paged() {
    let page = |n: i64, parts: i64, version: i64| {
        with(&said(), json!({"project_id": null, "body": "가", "body_parts": parts, "body_part": n, "version": version}))
    };
    let w = Web::start(board().set("/item?id=42", page(1, 6, 1)));
    let main = w.main("/item/42");
    has(&main, "1/6쪽");
    has(&main, "화면에서는 수정할 수 없어요");
    // 쪽 경계를 옮기려고 다음 쪽까지만 읽는다
    assert!(w.seen().iter().filter(|p| p.contains("part=")).all(|p| p == "/item?id=42&part=2"), "{:?}", w.seen());
    let w = Web::start(board().set("/item?id=42", page(1, 2, 1)).set("/item?id=42&part=2", page(2, 2, 2)));
    let main = w.main("/item/42");
    has(&main, "1/2쪽");
    has(&main, "화면에서는 수정할 수 없어요");
}

/// 쪽으로 나뉜 노트의 절 주소(`#절`)가 지금 쪽에 없으면 화면 JS 가 `/heads?id=` 로 「제목 id → 쪽」 표를 읽어 그 쪽으로 간다.
/// 표는 노트 화면과 같은 쪽 그리기(`mdhtml::page_heads`)로 만들고, 같은 id 는 처음 쪽이다. 이어 붙여 보이는 노트(5쪽까지)는 0(쪽 없이 연다).
#[test]
fn notes_test_heads_maps_sections_to_pages() {
    let w = Web::start(long_note_routes());
    let main = w.main("/item/9");
    has(&main, r#"<p class="turn">"#);
    has(&main, r##"<a href="#뒤-절">뒤 절</a>"##);
    assert!(
        w.seen().iter().filter(|p| p.contains("part=")).all(|p| p == "/item?id=9&part=2"),
        "쪽을 볼 때는 다음 쪽까지만 읽는다 {:?}",
        w.seen()
    );
    let one = w.main("/item/42");
    hasnt(&one, "turn");
    let (code, body) = w.get("/heads?id=9");
    assert_eq!(code, 200, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({"pages": {"앞-절": 1, "같음": 1, "뒤-절": 4, "끝": 6, "씻기": 6}}),
        "같은 id 는 처음 쪽, 첫 줄 제목은 빠진다, 제목 앞 이모지는 id 에 없다"
    );
    let (code, body) = w.get("/heads?id=8");
    assert_eq!((code, serde_json::from_str::<Value>(&body).unwrap()), (200, json!({"pages": {"하나": 0, "같음": 0, "같음-2": 0}})));
    for bad in ["x", "", "1234567890123456789"] {
        assert_eq!(w.get(&format!("/heads?id={bad}")).0, 400, "{bad}");
    }
}

#[test]
fn notes_test_item_page_has_no_refresh() {
    let w = Web::start(item_routes());
    for local in [true, false] {
        let body = inlined(&w.get_on("/item/42", local).1);
        let scripts = between_all(&body, "<script>", "</script>");
        // 화면 글 하나와 노트 곁 리베레토 칸 글 하나(칸은 주인 기기에서만 채운다)
        assert_eq!(scripts.len(), 2, "{local}");
        hasnt(&body, "setInterval(");
        has(scripts[0], "X-Engram-Seen");
        has(scripts[1], "/libretto/side");
    }
}

#[test]
fn notes_test_note_tiles_and_recent_list() {
    let mut c = Calls::new();
    let retro_t = json!({"href": format!("/notes?tag={RETRO}"), "name": "회고"});
    let memo_t = json!({"href": "/notes", "name": "노트"});
    let retro = |c: &mut Calls, n: Value| shown_tile(c, retro_t.clone(), "pages.retro_tile", view_data(&p27(), json!({"notes": n})));
    let memo = |c: &mut Calls, n: Value| shown_tile(c, memo_t.clone(), "pages.note_tile", view_data(&p27(), json!({"notes": n})));
    let retro_href = format!("/notes?tag={RETRO}");
    assert_eq!(retro(&mut c, notes()), tile("tile", &retro_href, "회고", 3, "어제 | 전체 4"));
    assert_eq!(memo(&mut c, notes()), tile("tile", "/notes", "노트", 1, "지식 1"));
    let main = board_main(no_retro_day(board()));
    hasnt(&main, "최근 노트");
    hasnt(&main, r#"<div class="tiles">"#);
    hasnt(&main, r#"class="card note""#);
    has(&main, r#"<a class="chip" href="/notes">노트 오늘 2</a>"#);
    hasnt(&main, r#"href="/item/42""#);
    for (last_day, when) in [("2026-10-27", "오늘"), ("2026-10-20", "10/20")] {
        let tags = notes()["tags"].as_array().unwrap().clone();
        let mut first = vec![with(&tags[0], json!({"last_day": last_day}))];
        first.extend(tags[1..].iter().cloned());
        assert_eq!(
            retro(&mut c, with(&notes(), json!({"tags": first}))),
            tile("tile", &retro_href, "회고", 3, &format!("{when} | 전체 4"))
        );
    }
    let tags = notes()["tags"].as_array().unwrap().clone();
    let untyped = with(&notes(), json!({"tags": [tags[0], tags[2]]}));
    assert_eq!(memo(&mut c, untyped), tile("tile", "/notes", "노트", 1, "종류 없음 1"));
    assert_eq!(retro(&mut c, no_notes()), tile("tile empty", &retro_href, "회고", 0, "아직 없어요"));
    assert_eq!(memo(&mut c, no_notes()), tile("tile empty", "/notes", "노트", 0, "아직 없어요"));
    let empty = board_main(no_retro_day(board()).set(P27_PATH, with(&p27(), json!({"notes": [], "notes_total": 0}))));
    has(&empty, r#"<a class="chip" href="/notes">노트 오늘 0</a>"#);
    hasnt(&empty, r#"class="card note""#);
}

#[test]
fn notes_test_triage_pill() {
    let main = board_main(board().set("/triage?limit=20", json!([said(), bot_note()])));
    assert_eq!(main.matches("확인 필요").count(), 1);
    has(
        between(&main, r#"<p class="fold attn" aria-label="확인할 것">"#, "</p>").unwrap(),
        format!(r#"<a class="pill warn" href="/notes?tag={TRIAGE}&amp;who=all">확인 필요 2</a>"#),
    );
    let (w, empty) = board_at(board().set("/triage?limit=20", json!([])), Opts::default());
    hasnt(&empty, "확인 필요");
    hasnt(w.main(&format!("/?view=week&at={AT}")), "확인 필요");
}

#[test]
fn notes_test_pages_never_call_find() {
    let w = Web::start(
        board()
            .set("/items?kind=note&q=%EC%97%94%EA%B7%B8%EB%9E%A8&limit=50", notes())
            .set(format!("/items?kind=note&tag={RETRO}&limit=50"), notes()),
    );
    let mut paths: Vec<String> = PAGES.iter().map(|p| (*p).to_owned()).collect();
    paths.extend(view_pages());
    paths.extend(["/notes?q=%EC%97%94%EA%B7%B8%EB%9E%A8".into(), format!("/notes?tag={RETRO}"), "/item/42".into()]);
    for path in &paths {
        assert_eq!(w.get(path).0, 200, "{path}");
    }
    let seen = w.seen();
    assert!(seen.contains(&format!("/items?kind=all&q={WORD}&limit=51")));
    assert!(seen.iter().any(|p| p == "/items?kind=note&q=%EC%97%94%EA%B7%B8%EB%9E%A8&limit=50"));
    assert_eq!(seen.iter().filter(|p| p.starts_with("/find")).count(), 0);
}

#[test]
fn notes_test_titles_link_to_item() {
    let note = item(20, "설계 메모", json!({"kind": "note", "status": "active", "project": "가계 부"}));
    let log = item(21, "오늘 한 일", json!({"kind": "note", "status": "active", "project": "가계 부", "tags": ["작업일지"]}));
    let w = Web::start(board().set("/project?id=2", with(&project(), json!({"notes": [note], "journal": [log]}))));
    let notes = w.main("/notes");
    for id in [42, 44] {
        has(&notes, format!(r#"<a href="/item/{id}?in=all">"#));
    }
    let project = w.main("/project/2");
    for id in [20, 21] {
        has(&project, format!(r#"<a href="/item/{id}">"#));
    }
}

// ======== Journal ========

fn log_row(id: i64, title: &str, at: &str) -> Value {
    json!({"id": id, "title": title, "excerpt": "첫 줄", "tags": ["작업일지"], "day": &at[..10], "occurred_at": at, "created_by": "mybot"})
}

fn linked_note(link_id: i64, label: &str, id: i64, title: &str, status: &str) -> Value {
    json!({"id": link_id, "kind": "related", "label": label, "props": {}, "item": {"id": id, "kind": "note", "title": title, "status": status}})
}

fn task_routes(logs: Value) -> Routes {
    let page = |id: i64, title: &str| with(&item(id, title, json!({})), json!({"project_id": 1, "body_parts": 1, "body_part": 1}));
    let links = json!({"out": [linked_note(1, "관련", 45, "일반 노트", "active")],
                       "in": [linked_note(2, "언급됨", 46, "작업일지 뒤", "active"), linked_note(3, "관련", 44, "작업일지 앞", "active"),
                              linked_note(4, "관련", 47, "취소한 작업일지", "cancelled")]});
    board()
        .set("/item?id=12", page(12, "API 붙이기"))
        .set("/links?id=12", links)
        .set("/journal?id=12", logs)
        .set("/item?id=13", page(13, "막힌 일"))
        .set("/links?id=13", no_links())
        .set("/journal?id=13", json!([]))
}

#[test]
fn journal_test_task_page_work_logs_in_time_order() {
    let logs = json!([log_row(44, "작업일지 앞", "2026-10-27T09:00:00+09:00"), log_row(46, "작업일지 뒤", "2026-10-27T10:00:00+09:00")]);
    let w = Web::start(task_routes(logs));
    let (code, body) = w.get("/item/12");
    assert_eq!(code, 200);
    let main = main_of(&body);
    in_order(
        &main,
        &[
            r#"<h2>작업일지 <span class="c">2</span></h2>"#,
            r#"<li class="wrow"><a href="/item/44">작업일지 앞</a><span class="wmeta"><span>10/27 09:00</span><span>mybot</span></span></li>"#,
            r#"<li class="wrow"><a href="/item/46">작업일지 뒤</a><span class="wmeta"><span>10/27 10:00</span><span>mybot</span></span></li>"#,
            r#"<h2>연결 <span class="c">"#,
        ],
    );
    let linked = main.split("<h2>연결").nth(1).unwrap();
    has(linked, r#"<a href="/item/45">일반 노트</a>"#);
    hasnt(linked, r#"href="/item/44""#);
    hasnt(linked, r#"href="/item/46""#);
}

#[test]
fn journal_test_cancelled_notes_never_on_item_page() {
    let w = Web::start(task_routes(json!([log_row(44, "작업일지 앞", "2026-10-27T09:00:00+09:00")])));
    let main = w.main("/item/12");
    hasnt(&main, "취소한 작업일지");
    has(&main, r#"<h2>연결 <span class="c">2</span></h2>"#);
}

#[test]
fn journal_test_task_and_project_pages_take_work_logs() {
    let w = Web::start(task_routes(json!([])));
    let form = |id: i64| {
        format!(
            r#"<form class="log fields" data-id="{id}"><textarea name="log" rows="3" maxlength="10000" placeholder="작업일지 남기기 | 첫 줄이 제목 | Cmd+Enter" aria-label="작업일지"></textarea><button class="pri">남기기</button><p class="said" role="status"></p></form>"#
        )
    };
    let body = w.page("/item/13");
    in_order(&main_of(&body), &[r#"<h2>작업일지 <span class="c">0</span></h2>"#, &form(13)]);
    let scripts = between_all(&body, "<script>", "</script>");
    assert_eq!(scripts.len(), 1);
    has(scripts[0], r#"op:"log""#);
    hasnt(scripts[0], "setInterval(");
    has(&body, r#"<template id="editor">"#);
    hasnt(w.body("/item/42"), r#"<form class="log"#);
    let w = Web::start(board().set("/project?id=2", project()));
    in_order(&w.main("/project/2"), &["<h2>최근 작업일지", &form(2)]);
}

#[test]
fn journal_test_task_page_without_work_logs() {
    let w = Web::start(task_routes(json!([])));
    let main = w.main("/item/13");
    has(&main, r#"<h2>작업일지 <span class="c">0</span></h2>"#);
    // 비었다는 말도, 빈 「연결」 칸도 없다(2027-01-02)
    for gone in ["아직 없어요", r#"<h2>연결 <span class="c">"#] {
        hasnt(&main, gone);
    }
    hasnt(w.main("/item/42"), r#"class="card journal""#);
    assert!(!w.seen().iter().any(|p| p == "/journal?id=42"));
}

#[test]
fn journal_test_project_page_notes_and_changes() {
    let change = json!({"type": "event", "received_at": "2026-10-29T08:33:00+09:00", "occurred_at": "2026-10-29T08:30:00+09:00",
                        "actor": "mybot", "item_id": 7, "kind": "task", "title": "가계부", "version": 2, "document_id": null,
                        "changes": {"status": "done"}});
    let w = Web::start(board().set("/changes?id=2&limit=20", json!([change])));
    let main = w.main("/project/2");
    in_order(
        &main,
        &[
            r#"<h2>최근 작업일지 <span class="c">"#,
            r#"<details id="changes"><summary>변경 기록"#,
            // 「봇이 한 일」과 같은 칸 모양이고, 여러 사람의 줄이 섞이므로 줄마다 이름표 딱지가 붙는다
            r#"<div class="bot"><h3>10월 29일 목요일</h3>"#,
            concat!(
                r#"<ul class="feed"><li class="f-done"><span class="tm">08:33</span><span class="act">완료</span>"#,
                r#"<span class="what"><span class="typ">할 일</span><a href="/item/7">가계부</a></span>"#,
                r#"<span class="meta"><span class="prop">mybot</span><span class="ref">7 | v2</span></span></li></ul>"#
            ),
        ],
    );
    // 노트도 연결도 없는 프로젝트라 그 칸이 없다
    for gone in ["<h2>메모", "<h2>노트", "<h2>연결"] {
        hasnt(&main, gone);
    }
    assert!(w.seen().iter().any(|p| p == "/changes?id=2&limit=20"));
    has(&main, r#"<summary>변경 기록 <span class="m">1개</span></summary>"#);
    // 받은 줄이 꽉 찼으면 더 있을 수 있다. 전체 수처럼 읽히지 않게 「최근」을 붙인다
    let full = Web::start(board().set("/changes?id=2&limit=20", Value::Array(vec![change.clone(); 20])));
    has(full.main("/project/2"), r#"<summary>변경 기록 <span class="m">최근 20개</span></summary>"#);
    let w = Web::start(board());
    has(w.main("/project/2"), "변경 기록이 없어요");
    hasnt(w.main("/inbox"), "변경 기록");
}

// ======== Markdown ========
// test_task_box_keeps_refresh 는 node 로 새로 고침 스크립트를 돌린다. 「파 browser」로 넘겼다(입력: board::box_script, BOX_HARNESS).

fn md_link(item_id: i64, title: &str, kind: &str, status: &str) -> Value {
    json!({"id": 100 + item_id, "kind": "related", "label": "관련", "props": {}, "item": {"id": item_id, "kind": kind, "title": title, "status": status}})
}

#[test]
fn notes_test_page_seams_move_and_warn_when_they_cannot() {
    // API 는 글자 수로 줄 가운데서 끊는다. 화면은 제목 앞 빈 줄로 경계를 옮겨 제목과 본문을 함께 다음 쪽에 보인다
    let page = |n: i64, v: i64, body: &str| {
        with(&said(), json!({"project_id": null, "body": body, "body_parts": 6, "body_part": n, "version": v}))
    };
    let parts = ["가가가\n\n## 절\n\n나나", "나\n\n다다", "다\n", "라\n", "마\n", "바"];
    let mut r = board();
    for (k, b) in parts.iter().enumerate() {
        r = r.set(format!("/item?id=42&part={}", k + 1), page(k as i64 + 1, 1, b));
    }
    let w = Web::start(r.clone().set("/item?id=42", page(1, 1, parts[0])));
    let one = w.main("/item/42");
    has(&one, r#"<div class="md"><p>가가가</p></div>"#);
    let two = w.main("/item/42?part=2");
    has(&two, r#"<div class="md"><h4 id="절">절</h4><p>나나나</p></div>"#);
    hasnt(&two, "본문을 끝까지 불러오지 못했어요");
    // 읽는 사이 판이 바뀌어 다시 읽어도 못 맞추면 API 쪽 그대로 보이고 새로고침하라고 알린다
    let w = Web::start(r.set("/item?id=42", page(1, 2, parts[0])));
    let two = w.main("/item/42?part=2");
    has(&two, "본문을 끝까지 불러오지 못했어요. 새로고침해 주세요");
    has(&two, "<p>나</p>");
    assert_eq!(w.seen().iter().filter(|p| *p == "/item?id=42").count(), 2, "판이 다르면 한 번 다시 읽는다 {:?}", w.seen());
}

#[test]
fn notes_test_seam_pages_render_on_their_own() {
    // 쪽 끝이 4천 자 넘는 코드 안이라 글자 수 자리로 끊긴다. 화면 쪽은 홀로 그려서(cont=false),
    // 쪽 머리의 짧은 정보 없는 울타리를 앞 쪽에서 열린 울타리로 잘못 짐작하지 않는다
    let page = |n: i64, body: &str| with(&said(), json!({"project_id": null, "body": body, "body_parts": 6, "body_part": n, "version": 1}));
    let long = "x = 1\n".repeat(800);
    let parts = [
        "가\n\n".to_owned(),
        format!("```\n짧음\n```\n```python\n{long}"),
        "x = 2\n```\n".to_owned(),
        "나\n".into(),
        "다\n".into(),
        "라".into(),
    ];
    let mut r = board().set("/item?id=42", page(1, &parts[0]));
    for (k, b) in parts.iter().enumerate() {
        r = r.set(format!("/item?id=42&part={}", k + 1), page(k as i64 + 1, b));
    }
    let w = Web::start(r.clone());
    let two = w.main("/item/42?part=2");
    // python 울타리라 숫자에 색이 든다(hilite.rs). 3쪽은 쪽 머리에 붙여 준 여는 울타리 줄로 같은 언어다
    has(&two, r#"<div class="md"><pre><code>짧음</code></pre><pre><code>x = <span class="hn">1</span>"#);
    let three = w.main("/item/42?part=3");
    has(&three, r#"<div class="md"><pre><code>x = <span class="hn">2</span></code></pre></div>"#);
    // 다음 쪽만 판이 다르면(읽는 사이 고쳐짐) 한 번 다시 읽고, 그래도 다르면 알린다
    let w = Web::start(r.clone().set(
        "/item?id=42&part=3",
        with(&said(), json!({"project_id": null, "body": parts[2], "body_parts": 6, "body_part": 3, "version": 2})),
    ));
    let two = w.main("/item/42?part=2");
    has(&two, "본문을 끝까지 불러오지 못했어요");
    assert_eq!(w.seen().iter().filter(|p| *p == "/item?id=42").count(), 2, "{:?}", w.seen());
    // 다른 쪽을 못 읽으면(판이 다른 것이 아님) 다시 읽지 않고 알린다
    let w = Web::start(r.set("/item?id=42&part=3", Value::Null));
    let two = w.main("/item/42?part=2");
    has(&two, "본문을 끝까지 불러오지 못했어요");
    assert_eq!(w.seen().iter().filter(|p| *p == "/item?id=42").count(), 1, "{:?}", w.seen());
}

#[test]
fn markdown_test_item_body_markdown() {
    // 이어 붙이는 한도(4만 자, 5쪽)를 넘는 노트라 쪽마다 따로 그린다. 쪽 경계는 블록 사이로 옮긴다:
    // 1쪽 끝에서 열린 코드 블록은 통째로 2쪽에 간다(n 쪽은 1~n+1 쪽을 읽는다)
    let page = |n: i64, body: &str| with(&said(), json!({"project_id": null, "body": body, "body_parts": 6, "body_part": n}));
    let w = Web::start(
        board()
            .set("/item?id=42", page(1, "## 둘째 제목\n- [ ] 할 일\n- [x] 완료한 일\n\n```py\n<script>alert(1)</script>\n"))
            .set("/item?id=42&part=2", page(2, "이어진 코드\n```\n**굵게** 와 [링크](https://ok.example)\n"))
            .set("/item?id=42&part=3", page(3, "끝")),
    );
    let main = w.main("/item/42");
    has(
        &main,
        format!(
            r#"<div class="md"><h4 id="둘째-제목">둘째 제목</h4><ul><li class="task">{BOX} 할 일</li><li class="task"><input type="checkbox" checked disabled> 완료한 일</li></ul></div>"#
        ),
    );
    hasnt(&main, r#"class="body""#);
    assert_eq!(md_check::check(&main).0, Vec::<String>::new());
    let main = w.main("/item/42?part=2");
    has(
        &main,
        r#"<div class="md"><pre><code>&lt;script&gt;alert(<span class="hn">1</span>)&lt;/script&gt;
이어진 코드</code></pre><p><strong>굵게</strong> 와 <a href="https://ok.example" rel="noopener noreferrer">링크</a></p></div>"#,
    );
    has(&main, "2/6쪽");
}

#[test]
fn markdown_test_note_li_markdown() {
    let cut = with(&said(), json!({"body": "- [ ] 할 일\n```\n열린 코드", "body_cut": true}));
    let wiki = with(&bot_note(), json!({"body": "[[위키 B]] 와 **굵게**"}));
    let w = Web::start(board().set("/project?id=2", with(&project(), json!({"notes": [cut], "journal": [wiki]}))));
    {
        let path = "/project/2";
        let main = w.main(path);
        // 노트와 작업일지 줄은 제목 한 줄이다. 본문 미리보기는 그리지 않는다(2026-12-17)
        has(&main, r#"<span class="wt"><a href="/item/42">회고</a></span><span class="wmeta">"#);
        has(&main, r#"<span class="wt"><a href="/item/43">봇 메모</a></span><span class="wmeta">"#);
        for gone in ["열린 코드", "굵게", r#"<div class="md">"#] {
            hasnt(&main, gone);
        }
    }
}

#[test]
fn markdown_test_titles_stay_plain() {
    let (title, task) = ("**굵게** 견본", "**굵은** 할 일");
    // 미리보기는 표기를 그리지 않고 떼어서 글자만 보인다(2026-12-03). 제목은 적힌 그대로다
    let (excerpt, plain) = ("## 둘째 제목 `코드`", r#"<span class="ex">둘째 제목 코드</span>"#);
    let f = found();
    let found = json!([with(&f[3], json!({"title": title, "excerpt": excerpt})), with(&f[0], json!({"title": task}))]);
    let w = Web::start(
        no_retro_day(board())
            .set(
                "/items?kind=note&limit=50",
                with(&notes(), json!({"items": [with(&notes()["items"][0], json!({"title": title, "excerpt": excerpt}))]})),
            )
            .set(format!("/items?kind=all&q={WORD}&limit=51"), found)
            .set(today_api(), with(&today(), json!({"tasks": [with(&open()[0], json!({"title": task}))]})))
            .set(
                P27_PATH,
                with(&p27(), json!({"notes": [pnote(42, title, json!(["회고"]), DAY27)], "tasks": [ptask(12, task, DAY27, json!({}))]})),
            ),
    );
    let cases: [(String, Vec<&str>); 4] = [
        (format!("/?at={DAY27}"), vec![task]),
        ("/notes".into(), vec![title, plain]),
        (format!("/search?q={WORD}"), vec![title, task, plain]),
        ("/tasks".into(), vec![task]),
    ];
    for (path, shown) in &cases {
        let main = w.main(path);
        assert!(!main.contains(r#"class="md""#), "{path}");
        assert!(!main.contains(excerpt), "{path}: 미리보기에 표기가 남았다");
        for text in shown {
            assert!(main.contains(text), "{path}: {text}");
        }
    }
}

#[test]
fn markdown_test_summary_stays_plain() {
    let p = project();
    let w = Web::start(
        board().set("/project?id=2", with(&p, json!({"project": with(&p["project"], json!({"summary": "**요약** 과 `코드`"}))}))),
    );
    let main = w.main("/project/2");
    has(&main, r#"<button type="button" class="val">**요약** 과 `코드`</button>"#);
    hasnt(&main, r#"class="md""#);
}

#[test]
fn markdown_test_open_name_and_quick_titles() {
    let one = json!([{"id": 50, "kind": "note", "title": "위키 B"}]);
    let two = json!([{"id": 50, "kind": "note", "title": "겹침"}, {"id": 51, "kind": "note", "title": "겹침"}]);
    let w = Web::start(
        board()
            .set("/names?q=%EC%9C%84%ED%82%A4+B&exact=1&limit=5", one.clone())
            .set("/names?q=%EA%B0%80%2F%EB%82%98%2F%EC%97%86%EC%9D%8C&exact=1&limit=5", json!([]))
            .set("/names?q=%EA%B2%B9%EC%B9%A8&exact=1&limit=5", two)
            .set(
                "/names?q=%EC%9C%84%ED%82%A4&limit=10",
                json!([{"id": 50, "kind": "note", "title": "위키 B", "project": "가계 부", "area_path": "개인 › 집", "excerpt": "본문 한 줄"},
                       {"id": 2, "kind": "project", "title": "위키 일감", "project": null, "area_path": "개인", "excerpt": ""},
                       {"id": 7, "kind": "task", "title": "위키 고치기", "project": null, "excerpt": ""}]),
            )
            .set(
                "/tags",
                json!({"tags": [{"tag": "요리", "n": 9, "notes": 7}, {"tag": "요리/메인", "n": 3, "notes": 3}, {"tag": "요리할 일", "n": 2, "notes": 0},
                                {"tag": "제주", "n": 1, "notes": 1}]}),
            )
            .set("/items?kind=note&tag=%EC%9A%94&limit=10", json!({"total": 0, "tags": [], "items": []}))
            .set(
                "/items?kind=note&tag=%EC%9A%94%EB%A6%AC&tag=%EC%A0%9C%EC%A3%BC&q=%EB%8B%AD+%EA%B5%AC%EC%9D%B4&limit=10",
                json!({"total": 1, "tags": [], "items": [{"id": 60, "title": "닭구이", "tags": ["요리", "제주"], "project": null, "excerpt": "닭 한 마리"}]}),
            ),
    );
    // 하나면 그 항목, 없으면 그 이름(폴더 경로면 마지막 조각)으로 새 노트 칸, 둘 이상이면 검색
    assert_eq!(w.redirect("/open?name=%EC%9C%84%ED%82%A4+B", true), (302, "/item/50".to_owned()));
    assert_eq!(
        w.redirect("/open?name=%EA%B0%80%2F%EB%82%98%2F%EC%97%86%EC%9D%8C", true),
        (302, "/notes?new=%EC%97%86%EC%9D%8C".to_owned())
    );
    assert_eq!(w.redirect("/open?name=%EA%B2%B9%EC%B9%A8", true), (302, "/search?q=%EA%B2%B9%EC%B9%A8".to_owned()));
    // 빠른 열기의 제목 찾기
    let (code, body) = w.get("/go?q=%EC%9C%84%ED%82%A4");
    assert_eq!(code, 200);
    // 줄마다 종류, 사는 곳(프로젝트, 없으면 영역), 본문 한 줄
    assert_eq!(
        body,
        concat!(
            r#"{"items": [{"href": "/item/50", "title": "위키 B", "kind": "note", "home": "가계 부", "line": "본문 한 줄"}, "#,
            r#"{"href": "/project/2", "title": "위키 일감", "kind": "project", "home": "개인", "line": ""}, "#,
            r#"{"href": "/item/7", "title": "위키 고치기", "kind": "task", "home": "", "line": ""}]}"#
        )
    );
    // #태그 만 치면 이름이 맞고 노트가 있는 태그 줄이 먼저(그 태그의 노트 목록으로), 그 아래 그 태그가 붙은 노트
    assert_eq!(
        w.get("/go?q=%23%EC%9A%94").1,
        concat!(
            r##"{"items": [{"href": "/notes?tag=%EC%9A%94%EB%A6%AC", "title": "#요리", "kind": "tag", "home": "노트 7", "line": ""}, "##,
            r##"{"href": "/notes?tag=%EC%9A%94%EB%A6%AC%2F%EB%A9%94%EC%9D%B8", "title": "#요리/메인", "kind": "tag", "home": "노트 3", "line": ""}]}"##
        )
    );
    // 뒤에 말을 더하면 태그 줄 없이 그 태그(여럿이면 모두)의 노트에서 찾는다
    assert_eq!(
        w.get("/go?q=%23%EC%9A%94%EB%A6%AC+%EB%8B%AD+%23%EC%A0%9C%EC%A3%BC+%EA%B5%AC%EC%9D%B4").1,
        r#"{"items": [{"href": "/item/60", "title": "닭구이", "kind": "note", "home": "", "line": "닭 한 마리"}]}"#
    );
    // # 만 있거나 API 가 모르는 주소면 빈 목록
    assert_eq!(w.get("/go?q=%23").1, r#"{"items": []}"#);
    assert_eq!(w.get("/go?q=%EC%97%86%EB%8A%94%EB%A7%90").1, r#"{"items": []}"#);
    // 찾을 말이 없으면 최근 연 항목을 싣는다. API 가 모르는 주소면(옛 API) 빈 목록이다
    assert_eq!(w.get("/go").1, r#"{"items": [], "recent": []}"#);
}

#[test]
fn markdown_test_item_page_wiki_link() {
    let links = json!({"out": [md_link(50, "위키 B", "note", "active"), md_link(2, "가계 부", "project", "active"), md_link(51, "겹친 제목", "note", "active"),
                               md_link(52, "겹친 제목", "note", "active"), md_link(53, "버린 노트", "note", "cancelled")],
                       "in": [md_link(50, "위키 B", "note", "active")]});
    let body = "[[위키 B]] [[위키 B|별칭]] [[가계 부]] [[겹친 제목]] [[버린 노트]] [[없는 노트]] ![[위키 B]]";
    let w = Web::start(
        board()
            .set("/item?id=42", with(&said(), json!({"project_id": null, "body": body, "body_parts": 1, "body_part": 1})))
            .set("/links?id=42", links),
    );
    has(
        w.main("/item/42"),
        concat!(
            r#"<div class="val md" tabindex="0" role="button" aria-label="본문 수정"><p data-l="0"><a href="/item/50">위키 B</a> <a href="/item/50">별칭</a> <a href="/project/2">가계 부</a> "#,
            // 이어진 곳이 없거나 하나로 정해지지 않는 이름은 찾아 열거나 새 노트로 가는 링크
            r#"<a class="wnew" href="/open?name=%EA%B2%B9%EC%B9%9C+%EC%A0%9C%EB%AA%A9">겹친 제목</a> "#,
            r#"<a class="wnew" href="/open?name=%EB%B2%84%EB%A6%B0+%EB%85%B8%ED%8A%B8">버린 노트</a> "#,
            r#"<a class="wnew" href="/open?name=%EC%97%86%EB%8A%94+%EB%85%B8%ED%8A%B8">없는 노트</a> ![[위키 B]]</p></div>"#
        ),
    );
}

// ======== Bots ========

#[test]
fn bots_test_bots_groups_with_many_actors() {
    let w = Web::start(board());
    let (code, body) = w.get("/bots");
    assert_eq!(code, 200);
    // 날짜를 고르지 않으면 오늘이고, 그날의 봇 기록 하나만 읽는다(최근 7일은 읽지 않는다)
    assert!(w.seen().iter().any(|p| *p == bots_api(&now_day())));
    assert!(!w.seen().iter().any(|p| p.starts_with("/activity?days=") || p.starts_with("/day?")));
    let main = main_of(&body);
    in_order(
        &main,
        &[
            r#"<div class="head"><a class="arr" href="/bots?day="#,
            "요일</h1></div>", // 오늘은 다음 날로 가는 단추와 「오늘」 단추가 없다
            r#"<h2>오늘 봇별 기록 <span class="c">봇 22</span></h2><ul class="rates bots">"#,
            r#"<details id="a-mybot""#,
            "<summary>mybot | 3건 | 완료 1 | 삭제 1 | 원문 1 | 마지막 08:33</summary>",
            r#"<details id="a-bot-21""#,
            r#"<details id="a-bot-01""#,
        ],
    );
    assert_eq!(main.matches(r#"<details id="a-"#).count(), 22);
    has(&main, r#"<p class="m"><a href="/bots/mybot">mybot 최근 7일 보기</a></p></details>"#);
    hasnt(&main, "<h3>");
    let open = main.match_indices("<details").filter(|(i, _)| {
        let tag = &main[i + 8..];
        tag[..tag.find('>').unwrap_or(tag.len())].contains(" open")
    });
    assert_eq!(open.count(), 22, "그날 한 일은 펼쳐 둔다");
    in_order(
        &main,
        &[
            r#"<summary>mybot | 3건 | 완료 1 | 삭제 1 | 원문 1 | 마지막 08:33</summary><ul class="feed">"#,
            concat!(
                r#"<li class="f-done"><span class="tm">08:20</span><span class="act">완료</span><span class="what"><span class="typ">할 일</span>"#,
                r#"<a href="/item/7">가계부</a></span><span class="meta"><span class="ref">7 | v2</span></span></li>"#
            ),
            concat!(
                r#"<li class="f-raw"><span class="tm">08:10</span><span class="act">원문</span><span class="what">mybot 원문</span>"#,
                r#"<span class="meta"><span class="ref">원문 55</span></span></li></ul><p class="m">"#
            ),
        ],
    );
    hasnt(&main, "flowsw");
    hasnt(&main, "moresw"); // 10줄 이하면 스위치가 없다
    hasnt(&main, "f-old");
    hasnt(&main, "외 ");
}

#[test]
fn bots_test_bots_pick_a_day() {
    let day = "2026-10-29";
    let cut = json!([with(&mybot(), json!({"total": 1200}))]);
    let w = Web::start(board().set(bots_api(day), cut).set(bots_api("2026-10-28"), json!([])));
    let main = w.main(&format!("/bots?day={day}"));
    in_order(
        &main,
        &[
            r#"<a class="arr" href="/bots?day=2026-10-28" aria-label="전날">"#,
            "<h1>10월 29일 목요일</h1>",
            r#"<a class="arr" href="/bots?day=2026-10-30" aria-label="다음 날">"#,
            r#"<a class="chip" href="/bots">오늘</a></div>"#,
            r#"<details id="a-mybot" class="bot" open>"#,
            r#"</ul><p class="m">더 있는 1197건은 가져오지 않았어요</p><p class="m"><a href="/bots/mybot">mybot 최근 7일 보기</a></p></details>"#,
        ],
    );
    hasnt(&main, "지금 하는 일");
    hasnt(&main, r#"class="rates bots""#);
    has(w.main("/bots?day=2026-10-28"), "이 날 봇이 남긴 것이 없어요");
    for bad in ["/bots?day=2026-13-01", "/bots?day=tomorrow", "/bots?day=9998-01-01"] {
        assert_eq!(w.get(bad).0, 404, "{bad}");
    }
}

#[test]
fn bots_test_bots_one_actor_page() {
    let rows: Vec<Value> = (1..=45).rev().map(|n| doc_change(100 + n, "mybot", &format!("2026-10-29T07:{n:02}:00+09:00"))).collect();
    let w = Web::start(
        board()
            .set("/activity?days=7&per_actor=200&actor=mybot", json!([with(&mybot(), json!({"total": 45, "rows": rows}))]))
            .set("/activity?days=7&per_actor=200&actor=nobody", json!([])),
    );
    let (code, body) = w.get("/bots/mybot");
    assert_eq!(code, 200);
    assert!(w.seen().iter().any(|p| p == "/activity?days=7&per_actor=200&actor=mybot"));
    let main = main_of(&body);
    // assertRegex(main, r'<details id="a-mybot"[^>]* open>')
    let tag = main.split(r#"<details id="a-mybot""#).nth(1).unwrap();
    assert!(tag[..tag.find('>').unwrap()].ends_with(" open"), "{}", &tag[..200]);
    // 최근 10줄만 펴 둔다(12/18 넓은 화면도). 그 뒤 줄은 표시만 달고 CSS 가 접으며, 스위치가 줄 수를 말한다
    assert_eq!(main.matches(r#"<li class="f-raw">"#).count(), 10);
    assert_eq!(main.matches(r#"<li class="f-raw f-old">"#).count(), 35);
    has(&main, r#"</ul><details id="m-mybot" class="moresw"><summary>나머지 35줄</summary></details>"#);
    assert_eq!(main.matches("<h3>").count(), 1, "같은 날은 한 번만 적는다");
    hasnt(&main, "외 ");
    has(body.split(r#"<main id="main">"#).next().unwrap(), r#"href="/bots" class="on""#);
    has(w.main("/bots/nobody"), "최근 7일 동안 남긴 것이 없어요");
    // 잘렸으면 보이는 가장 옛 줄의 날로 가는 링크를 단다. 거기서 전날 화살표로 이어서 본다
    let cut =
        Web::start(board().set("/activity?days=7&per_actor=200&actor=mybot", json!([with(&mybot(), json!({"total": 245, "rows": rows}))])));
    has(cut.main("/bots/mybot"), r#"<p class="m"><a href="/bots?day=2026-10-29#a-mybot">외 200건 | 날짜별로 보기</a></p>"#);
    let (code, body) = w.get("/bots/a%20b");
    assert_eq!(code, 404);
    has(&body, "없는 페이지예요");
}

#[test]
fn bots_test_bots_purge_line() {
    let w = Web::start(board());
    has(
        w.main("/bots"),
        concat!(
            r#"<li class="f-del"><span class="tm">08:33</span><span class="act">삭제</span>"#,
            r#"<span class="what">원문 #57 지워짐 | 항목 1개 | 지운 사람 user | 이유 잘못 넣음</span><span class="meta"></span></li>"#
        ),
    );
}

#[test]
fn bots_test_bot_tile() {
    let mut c = Calls::new();
    // pages.BOT_TILE 의 값 함수는 다리를 건너지 못해 None 으로 간다
    let mut shown = |groups: Value| {
        shown_tile(
            &mut c,
            json!({"href": "/bots", "name": "봇이 한 일", "value": null}),
            "pages.bot_tile",
            view_data(&p27(), json!({"activity": groups})),
        )
    };
    assert_eq!(shown(bots()), tile("tile", "/bots", "봇이 한 일", "기록 3", "마지막 10/29 08:33 mybot"));
    let today =
        json!([bot_group("mybot", "2026-10-27T08:33:00+09:00", 5, 2, None), bot_group("other", "2026-10-27T07:00:00+09:00", 1, 1, None)]);
    assert_eq!(shown(today), tile("tile", "/bots", "봇이 한 일", "기록 3", "08:33 mybot"));
    assert_eq!(shown(json!([])), tile("tile empty", "/bots", "봇이 한 일", "기록 0", "아직 없어요"));
    let w = Web::start(board());
    w.get("/?view=week&at=2026-10-27");
    assert!(w.seen().iter().any(|p| p == "/activity?days=7&per_actor=3"));
    let tiles = tiles_of(&w.main("/?view=week&at=2026-10-27"));
    in_order(&tiles, &[r#"<span class="sub">분류</span>"#, r#"<span class="sub">봇이 한 일</span>"#]);
}

#[test]
fn bots_test_bots_empty() {
    let w = Web::start(board().set(bots_api(&now_day()), json!([])));
    let main = w.main("/bots");
    has(&main, "이 날 봇이 남긴 것이 없어요");
    hasnt(&main, "<details");
}

/// 봇 묶음: 되돌릴 수 있는 7일 안의 날이면 `/sets` 를 한 번 읽어 봇마다 그날 묶음을 맨 끝에 접어 두고(줄 전체가 묶음 화면으로),
/// 묶음 화면은 바뀐 항목과 「묶음 되돌리기」를 보인다. 없는 묶음은 404, 숫자가 아닌 번호는 없는 페이지다.
#[test]
fn bots_test_sets_fold_and_page() {
    let today = now_day();
    let at = |hm: &str| format!("{today}T{hm}:00+09:00");
    let row = |id: i64, actor: &str, hm: &str| {
        json!({"id": id, "actor": actor, "why": null, "source": null, "started_at": at(hm), "last_at": at(hm), "reverted_at": null,
               "reverted_by": null, "live": false, "can_revert": true, "items": 1, "made": 1, "links": 0, "titles": [format!("{actor} 묶음 {id}")]})
    };
    let sets = json!({"total": 2, "rows": [row(12, "mybot", "08:30"), row(11, "bot-01", "08:00")]});
    let one = with(
        &row(12, "mybot", "08:30"),
        json!({"kept": [], "links": [],
        "items": [{"item_id": 7, "title": "가계부", "kind": "task", "status": "todo", "version": 1, "made": true, "fields": [], "at": at("08:30")}]}),
    );
    let w = Web::start(board().set("/sets?days=1&limit=200", sets).set("/set?id=12", one).fail(
        "/set?id=13",
        404,
        json!({"error": "not_found"}),
    ));
    let main = w.main("/bots");
    in_order(
        &main,
        &[
            r#"<details id="a-mybot""#,
            r#"<details class="fold sets"><summary>묶음 1</summary>"#,
            r#"href="/sets/12""#,
            "mybot 묶음 12",
            r#"<p class="m"><a href="/bots/mybot">mybot 최근 7일 보기</a></p></details>"#,
            r#"<details id="a-bot-21""#,
            r#"<details id="a-bot-01""#,
            r#"href="/sets/11""#,
        ],
    );
    assert_eq!(main.matches(r#"<details class="fold sets">"#).count(), 2, "묶음이 있는 봇에만");
    hasnt(&main, "<details class=\"fold sets\" open"); // 접어 둔다
    let page = w.main("/sets/12");
    in_order(
        &page,
        &[
            r#"<a class="arr" href="/bots""#,
            "<h1>mybot 묶음 12</h1>",
            "mybot | 08:30",
            r#"<button type="button" class="bad" data-set="12">묶음 되돌리기</button>"#,
            "바뀐 항목",
            r#"href="/item/7""#,
            "새로 만듦",
        ],
    );
    // 묶음 화면에서도 메뉴는 「봇이 한 일」에 불이 들어온다
    has(w.body("/sets/12"), r#"<a href="/bots" class="on" aria-current="page">"#);
    assert_eq!(w.get("/sets/13").0, 404);
    assert_eq!(w.get("/sets/abc").0, 404);
    // 7일이 지난 날은 묻지 않는다
    let old = Dt::now_kst().days(-8).fmt("%Y-%m-%d");
    w.get(&format!("/bots?day={old}"));
    assert!(!w.seen().iter().any(|p| p.starts_with("/sets?days=9")), "{:?}", w.seen());
}

#[test]
fn bots_test_purged_item_page() {
    let gone = json!({"purge_id": 3, "purged_at": "2026-10-29T08:33:00+09:00", "actor": "user", "reason": "잘못 넣음"});
    let missing = json!({"error": "not_found"});
    let w = Web::start(
        board()
            .fail("/item?id=99", 404, json!({"error": "not_found", "purged": gone}))
            .fail("/project?id=99", 404, missing.clone())
            .set("/changes?id=99&limit=20", json!([]))
            .fail("/item?id=98", 404, missing.clone())
            .fail("/project?id=98", 404, missing)
            .set("/changes?id=98&limit=20", json!([])),
    );
    for local in [true, false] {
        for path in ["/item/99", "/project/99"] {
            let (code, body) = w.get_on(path, local);
            assert_eq!(code, 410, "{path}");
            let main = main_of(&body);
            has(&main, "<h1>이 항목은 지워졌어요</h1>");
            has(&main, "10/29 08:33 | user | 이유 잘못 넣음");
        }
        for path in ["/item/98", "/project/98"] {
            let (code, body) = w.get_on(path, local);
            assert_eq!(code, 404, "{path}");
            has(&body, "없는 페이지예요");
        }
    }
}

// ======== SaidBy ========

fn said_doc(id: i64, at: &str, said_by: &str, text: &str, actor: &str) -> Value {
    with(&doc_change(id, actor, at), json!({"said_by": said_by, "text": text}))
}

fn said_event(item_id: i64, at: &str, said_by: Value, title: &str, actor: &str, document_id: Value, changes: Option<Value>) -> Value {
    json!({"type": "event", "received_at": at, "occurred_at": at, "actor": actor, "item_id": item_id, "kind": "task", "title": title,
           "version": 1, "document_id": document_id, "said_by": said_by, "changes": changes.unwrap_or_else(|| json!({"title": title}))})
}

fn asked() -> Vec<Value> {
    vec![
        said_event(61, "2026-10-29T08:40:00+09:00", json!("user"), "시킨 할 일", "mybot", json!(60), None),
        said_doc(60, "2026-10-29T08:40:00+09:00", "user", "할 일 넣어 줘", "mybot"),
        said_event(63, "2026-10-29T08:30:00+09:00", json!("bot"), "봇 메모 정리", "mybot", json!(62), None),
        said_doc(62, "2026-10-29T08:30:00+09:00", "bot", "봇 메모", "mybot"),
        said_event(61, "2026-10-29T08:20:00+09:00", Value::Null, "시킨 할 일", "mybot", Value::Null, Some(json!({"status": "done"}))),
    ]
}

fn said_bot() -> Value {
    let a = asked();
    json!({"actor": "mybot", "total": 5, "today": 5, "asked": 2, "asked_today": 2, "last_at": a[0]["received_at"], "rows": a})
}

fn owner_rows() -> Vec<Value> {
    vec![
        said_event(7, "2026-10-29T09:00:00+09:00", Value::Null, "가계부", "user", Value::Null, Some(json!({"day": "2026-10-30"}))),
        said_doc(70, "2026-10-29T08:50:00+09:00", "user", "화면에서 더함", "user"),
    ]
}

fn owner_group() -> Value {
    let r = owner_rows();
    json!({"actor": "user", "total": 2, "today": 2, "asked": 1, "asked_today": 1, "last_at": r[0]["received_at"], "rows": r})
}

fn said_routes() -> Routes {
    let groups = json!([owner_group(), said_bot(), bot_group("other", "2026-10-29T07:00:00+09:00", 1, 1, None)]);
    board()
        .set("/activity?days=7&per_actor=3", first_rows(&groups, 3))
        .set(bots_api(&now_day()), day_feed(&groups))
        .set("/activity?days=7&per_actor=30", groups)
        .set("/activity?days=7&per_actor=200&actor=user", json!([owner_group()]))
        .set("/activity?days=7&per_actor=200&actor=mybot", json!([said_bot()]))
        .set("/changes?id=2&limit=20", json!([owner_rows()[0], asked()[0]]))
}

#[test]
fn said_by_test_who_table() {
    let mut c = Calls::new();
    for (actor, said_by, want) in [
        ("user", Value::Null, "나"),
        ("user", json!("user"), "나"),
        ("mybot", json!("user"), "나 | mybot이 넣음"),
        ("mybot", json!("bot"), "mybot"),
        ("mybot", Value::Null, "mybot"),
        ("other", Value::Null, "other"),
    ] {
        assert_eq!(c.ok("pages.who", json!([actor, said_by, "user"])), json!(want), "{actor} {said_by}");
    }
    assert_eq!(c.ok("pages.who", json!(["user", null, null])), json!("user"));
}

#[test]
fn said_by_test_bots_rows_have_no_asked_mark() {
    let w = Web::with(said_routes(), opts_owner("user"));
    for path in ["/bots", "/bots/mybot"] {
        let main = w.main(path);
        let mine = main.split(r#"<details id="a-mybot""#).nth(1).unwrap().split("</details>").next().unwrap();
        let rows: Vec<String> = between_all(mine, "<li ", "</li>").iter().map(|r| format!("<li {r}</li>")).collect();
        // 원문 줄은 그 원문에서 나온 줄에 들어간다. 제목과 같은 글이면 원문을 되풀이하지 않는다
        assert_eq!(
            rows,
            [
                concat!(
                    r#"<li class="f-new"><span class="tm">08:40</span><span class="act">생성</span><span class="what"><span class="typ">할 일</span>"#,
                    r#"<a href="/item/61">시킨 할 일</a></span><span class="meta"><span class="ref">61 | v1</span></span>"#,
                    r#"<span class="sub"><b>원문</b>할 일 넣어 줘</span></li>"#
                ),
                concat!(
                    r#"<li class="f-new"><span class="tm">08:30</span><span class="act">생성</span><span class="what"><span class="typ">할 일</span>"#,
                    r#"<a href="/item/63">봇 메모 정리</a></span><span class="meta"><span class="ref">63 | v1</span></span></li>"#
                ),
                concat!(
                    r#"<li class="f-done"><span class="tm">08:20</span><span class="act">완료</span><span class="what"><span class="typ">할 일</span>"#,
                    r#"<a href="/item/61">시킨 할 일</a></span><span class="meta"><span class="ref">61 | v1</span></span></li>"#
                ),
            ],
            "{path}"
        );
    }
}

#[test]
fn said_by_test_bots_split_counts() {
    let w = Web::with(said_routes(), opts_owner("user"));
    let main = w.main("/bots");
    has(&main, "<summary>mybot | 3건 | 완료 1 | 생성 2 | 내가 시킴 2 | 마지막 08:40</summary>");
    has(&main, "<summary>other | 1건 | 원문 1 | 마지막 07:00</summary>");
    let board = w.main(&format!("/?at={AT}"));
    has(
        card_of(&board, "bot"),
        format!(
            r#"<h2>봇이 한 일 <span class="c">오늘 기록 6 | 내가 시킴 2</span><a class="more" href="/bots">더보기{}</a></h2>"#,
            icon("chevron-right")
        ),
    );
    hasnt(&board, r#"href="/bots">봇 기록"#);
    let week = w.main(&format!("/?view=week&at={AT}"));
    has(&week, tile("tile", "/bots", "봇이 한 일", "기록 6", "08:40 mybot | 내가 시킴 2"));
}

#[test]
fn said_by_test_owner_group_not_in_bots() {
    let w = Web::with(said_routes(), opts_owner("user"));
    let main = w.main("/bots");
    hasnt(&main, r#"id="a-user""#);
    assert_eq!(attr_all(&main, r#"<details id="a-"#), ["mybot", "other"]);
    has(w.main("/bots/user"), "최근 7일 동안 남긴 것이 없어요");
    let day = w.main(&format!("/?at={AT}"));
    has(card_of(&day, "bot"), r#"<span class="c">오늘 기록 6 | 내가 시킴 2</span>"#);
    hasnt(&day, "09:00");
    hasnt(&day, "화면에서 더함");
    let project = w.main("/project/2");
    let changes = project.split(r#"<details id="changes">"#).nth(1).unwrap();
    // 내가 한 줄은 「나」, 봇이 내 말로 넣은 줄도 그 봇의 이름표만 단다. 「내가 시킴」은 줄마다 달지 않는다(UI 규칙 6)
    assert_eq!(changes.matches("내가 시킴").count(), 0, "{changes}");
    in_order(
        changes,
        &[
            r#"<li class="f-edit"><span class="tm">09:00</span><span class="act">수정</span>"#,
            r#"<a href="/item/7">가계부</a></span><span class="meta"><span class="prop">나</span><span class="prop">날짜 10/30</span><span class="ref">7 | v1</span>"#,
            r#"<li class="f-new"><span class="tm">08:40</span><span class="act">생성</span>"#,
            r#"<a href="/item/61">시킨 할 일</a></span><span class="meta"><span class="prop">mybot</span><span class="ref">61 | v1</span>"#,
        ],
    );
}

#[test]
fn said_by_test_item_and_journal_show_who() {
    let logs = json!([
        with(&log_row(44, "작업일지 앞", "2026-10-27T09:00:00+09:00"), json!({"said_by": "user"})),
        with(&log_row(46, "작업일지 뒤", "2026-10-27T10:00:00+09:00"), json!({"said_by": "bot"})),
        with(&log_row(48, "주인 작업일지", "2026-10-27T11:00:00+09:00"), json!({"created_by": "user", "said_by": "user"}))
    ]);
    let told = with(&item(12, "API 붙이기", json!({})), json!({"said_by": "user", "project_id": 1, "body_parts": 1, "body_part": 1}));
    let own = with(&bot_note(), json!({"project_id": null, "body_parts": 1, "body_part": 1}));
    let n = notes();
    let found =
        with(&n, json!({"items": [with(&n["items"][0], json!({"said_by": "user"})), with(&n["items"][1], json!({"said_by": "bot"}))]}));
    let w = Web::with(
        board()
            .set("/item?id=12", told)
            .set("/links?id=12", no_links())
            .set("/journal?id=12", logs)
            .set("/item?id=43", own)
            .set("/links?id=43", no_links())
            .set("/items?kind=note&limit=50", found),
        opts_owner("user"),
    );
    let main = w.main("/item/12");
    has(&main, r#"<span class="m">할 일 | 10월 27일 화요일 | 나 | mybot이 넣음</span>"#);
    in_order(
        &main,
        &[
            r#"<a href="/item/44">작업일지 앞</a><span class="wmeta"><span>10/27 09:00</span><span>나</span><span>mybot이 넣음</span></span></li>"#,
            r#"<a href="/item/46">작업일지 뒤</a><span class="wmeta"><span>10/27 10:00</span><span>mybot</span></span></li>"#,
            r#"<a href="/item/48">주인 작업일지</a><span class="wmeta"><span>10/27 11:00</span><span>나</span></span></li>"#,
        ],
    );
    has(w.main("/item/43"), r#"<details class="props"><summary><span class="m">10월 27일 화요일 | mybot</span>"#);
    // 노트 목록은 올해가 아닌 날짜에 연도를 붙인다. 해가 바뀌어도 같은 글이 나오게 시계를 그해에 둔다
    w.clock(Some("2026-12-20T09:00:00+09:00"));
    // 기본 목록은 내 글만이라(2026-12-20) 봇이 넣은 줄은 「전체」 에서 본다. 줄의 링크는 그 조건을 싣는다(노트 1-2)
    let notes = w.main("/notes?who=all");
    in_order(
        &notes,
        &[
            r#"<a href="/item/42?in=who%3Aall">회고</a><span class="ex">오늘 엔그램 관련해서</span></span><span class="badge">10/27 | 나 | mybot이 넣음</span>"#,
            r#"<a href="/item/44?in=who%3Aall">작업일지 한 줄</a></span><span class="badge">10/27 | mybot</span>"#,
        ],
    );
}

#[test]
fn said_by_test_project_notes_show_who() {
    let logs = json!([
        item(45, "시킨 작업일지", json!({"kind": "note", "status": "active", "tags": ["작업일지"], "said_by": "user"})),
        item(
            46,
            "주인 작업일지",
            json!({"kind": "note", "status": "active", "tags": ["작업일지"], "said_by": "user", "created_by": "user"})
        )
    ]);
    let w = Web::with(
        board().set("/project?id=2", with(&project(), json!({"notes": [said(), bot_note()], "journal": logs}))),
        opts_owner("user"),
    );
    let main = w.main("/project/2");
    in_order(
        &main,
        &[
            r#"<span class="wt"><a href="/item/42">회고</a></span><span class="wmeta"><span>10/27</span><span>나</span><span>mybot이 넣음</span></span>"#,
            r#"<span class="wt"><a href="/item/43">봇 메모</a></span><span class="wmeta"><span>10/27</span><span>mybot</span></span>"#,
            r#"<h2>최근 작업일지 <span class="c">"#,
            r#"<span class="wt"><a href="/item/45">시킨 작업일지</a></span><span class="wmeta"><span>10/27</span><span>나</span><span>mybot이 넣음</span></span>"#,
            r#"<span class="wt"><a href="/item/46">주인 작업일지</a></span><span class="wmeta"><span>10/27</span><span>나</span></span>"#,
        ],
    );
}

/// 할 일 화면은 내일부터 일요일까지의 일을 「이번 주」로 잇는다. 끝낸 일과 오늘 것은 빼고, 못 읽으면 그 묶음만 없다.
/// 같은 답의 날짜 없는 할 일은 「완료 N」처럼 접힌 줄로 두어, 줄을 눌러 수정 칸에서 날짜를 정한다.
#[test]
fn board_test_tasks_page_lists_the_rest_of_the_week() {
    let loose = json!([
        {"id": 80, "title": "언젠가 <b>", "status": "todo", "project": "engram", "before": [{"id": 90, "title": "앞 <일>"}, {"id": 91, "title": "둘째"}]},
        {"id": 81, "title": "막힌 언젠가", "status": "blocked", "project": null},
    ]);
    let rest = period(
        "2026-10-28",
        Some("2026-11-01"),
        Some("2026-10-27"),
        json!({"tasks": [
            ptask(70, "주말 준비", "2026-10-31", json!({"project": "engram", "status": "blocked", "block_kind": "hold"})),
            ptask(71, "끝낸 일", "2026-10-29", json!({"status": "done"})),
            ptask(72, "오늘 것", "2026-10-27", json!({})),
        ], "undated": loose, "undated_total": 5}),
    );
    let w = Web::start(board().set("/day?date=2026-10-27", today()).set("/period?from=2026-10-28&to=2026-11-01", rest));
    w.clock(Some("2026-10-27T10:00:00+09:00"));
    let main = w.main("/tasks");
    in_order(
        &main,
        &[
            r#"<h3>오늘 <span class="c">3</span></h3>"#,
            r#"<h3>이번 주 <span class="c">1</span></h3>"#,
            r#"<li class="open" data-id="70" tabindex="0">"#,
            // 막힌 일만 종류 칩(보류)이 날짜 앞에 선다
            r#"<span>주말 준비&ensp;<span class="pj">engram</span></span><span class="badge"><span class="state hold">보류</span> 10/31 토</span></li>"#,
            r#"<details id="done">"#,
            // 날짜 없는 할 일은 카드 안의 접힌 줄이다. 줄은 다른 할 일과 같은 모양이라 누르면 수정 칸이 열린다
            r#"</details><details id="undated"><summary>날짜 없는 할 일 5</summary><ul class="log">"#,
            r#"<li class="open" data-id="80" tabindex="0"><button type="button" class="tick" data-op="done""#,
            // 안 끝난 앞일은 칩이 아니라 흐린 글이다. 둘 이상이면 첫 제목과 나머지 수
            r#"<span>언젠가 &lt;b&gt;&ensp;<span class="pj">engram</span></span><span class="badge">먼저 할 일: 앞 &lt;일&gt; 외 1</span></li>"#,
            r#"<li class="open" data-id="81" tabindex="0">"#,
            // 종류를 고르지 않은 막힌 일도 「막힘」 칩으로 보인다
            r#"<span>막힌 언젠가</span><span class="badge"><span class="state blocked">막힘</span></span></li></ul><p class="m">외 3개</p></details>"#,
            "</section>",
        ],
    );
    hasnt(&main, "끝낸 일");
    hasnt(&main, "오늘 것");
    hasnt(&main, "날짜 없는 할 일 3개");
    // 그 기간을 못 읽어도 화면은 뜬다. 날짜 없는 할 일은 오늘 답의 수만 적는다
    let w = Web::start(board().set("/day?date=2026-10-27", today()));
    w.clock(Some("2026-10-27T10:00:00+09:00"));
    let main = w.main("/tasks");
    has(&main, r#"<h3>오늘 <span class="c">3</span></h3>"#);
    hasnt(&main, "이번 주");
    in_order(&main, &["</section>", r#"<p class="m">날짜 없는 할 일 3개</p>"#]);
    hasnt(&main, r#"<details id="undated">"#);
    // 일요일에는 남은 날이 없어 오늘 하루만 묻고, 거기서 날짜 없는 할 일을 얻는다
    let sunday = period(
        "2026-11-01",
        None,
        None,
        json!({"tasks": [ptask(73, "일요일 것", "2026-11-01", json!({}))],
        "undated": [{"id": 80, "title": "언젠가", "status": "todo", "project": null}], "undated_total": 1}),
    );
    let w = Web::start(
        board()
            .set("/day?date=2026-11-01", with(&today(), json!({"date": "2026-11-01"})))
            .set("/period?from=2026-11-01&to=2026-11-01", sunday),
    );
    w.clock(Some("2026-11-01T10:00:00+09:00"));
    let main = w.main("/tasks");
    hasnt(&main, "이번 주");
    hasnt(&main, "일요일 것");
    has(&main, r#"<details id="undated"><summary>날짜 없는 할 일 1</summary>"#);
    // 날짜 없는 할 일이 없으면 접힌 줄 없이 한 줄만 적는다
    let none = period("2026-10-28", Some("2026-11-01"), Some("2026-10-27"), json!({}));
    let w = Web::start(board().set("/day?date=2026-10-27", today()).set("/period?from=2026-10-28&to=2026-11-01", none));
    w.clock(Some("2026-10-27T10:00:00+09:00"));
    let main = w.main("/tasks");
    has(&main, r#"<p class="m">날짜 없는 할 일이 없어요</p>"#);
    hasnt(&main, r#"<details id="undated">"#);
}

#[test]
fn said_by_test_done_row_shows_who() {
    let told = with(&done(), json!({"done_by": "mybot", "done_said_by": "user"}));
    let mine = with(&done(), json!({"id": 15, "title": "내가 완료한 일", "done_by": "user", "done_said_by": null}));
    let t = today();
    let today = with(
        &t,
        json!({"done": [told, mine], "tasks": [open()[0], told, mine], "journal": with(&t["journal"], json!({"done": [told, mine]}))}),
    );
    let w = Web::with(board().set(today_api(), today.clone()).set("/day?date=2026-10-27", today), opts_owner("user"));
    {
        let path = "/tasks";
        let main = w.main(path);
        has(&main, tick("done", 14, "완료한 일", r#"<span class="badge">완료 21:05 | 나 | mybot이 넣음</span>"#));
        has(&main, tick("done", 15, "내가 완료한 일", r#"<span class="badge">완료 21:05 | 나</span>"#));
    }
}

// ======== Views ========
// 표 GLYPHS 는 상수라 바꿔 끼우는 시험은 없다. 바뀌지 않은 표는 views_test_glyphs_in_rows_and_legend 가 본다.
// test_refresh_waits_for_typing_not_focus 는 node 로 스크립트를 돌린다. 「파 browser」로 넘겼다(입력: board::refresh_script, REFRESH_HARNESS).

/// `Views.main(path, routes)`.
fn vmain(path: &str, routes: Routes) -> String {
    let w = Web::start(routes);
    let (code, body) = w.get(path);
    assert_eq!(code, 200, "{path}");
    main_of(&body)
}

/// 시계를 맞춘 화면의 main.
fn vmain_at(path: &str, routes: Routes, when: &str) -> String {
    let w = Web::start(routes);
    w.clock(Some(when));
    let (code, body) = w.get(path);
    assert_eq!(code, 200, "{path}");
    main_of(&body)
}

fn more(name: &str, count: &str, href: &str) -> String {
    format!(r#"<h2>{name} <span class="c">{count}</span><a class="more" href="{href}">더보기{}</a></h2>"#, icon("chevron-right"))
}

/// `re.search(r'<div class="seg">(.*?)</div>', body)[1]`.
fn seg(body: &str) -> &str {
    between(body, r#"<div class="seg">"#, "</div>").unwrap()
}

/// `re.findall(r'<a href="([^"]*)" class="on"', s)`.
fn on_hrefs(s: &str) -> Vec<&str> {
    attr_all(s, r#"<a href=""#).into_iter().filter(|h| s.contains(&format!(r#"<a href="{h}" class="on""#))).collect()
}

/// `re.findall(r'>([^<]*)</a>', s)`.
fn link_texts(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(k) = s[i..].find('>') {
        let from = i + k + 1;
        let end = s[from..].find('<').map_or(s.len(), |j| from + j);
        if s[end..].starts_with("</a>") {
            out.push(&s[from..end]);
            i = end + 4;
        } else {
            i = from;
        }
    }
    out
}

#[test]
fn views_test_dashboard_title_and_nav() {
    let w = Web::start(board());
    let body = w.body(&format!("/?at={AT}"));
    has(&body, "<title>대시보드 - Engram</title>");
    has(&body, nav_top());
    // 제목은 /day 로 가지 않는다(같은 날이 한 화면)
    has(
        main_of(&body),
        format!(
            r#"<div class="head">{}<h1>10월 29일 목요일</h1>{}</div>"#,
            arr("/?view=day&amp;at=2026-10-28", "< 어제"),
            arr("/?view=day&amp;at=2026-10-30", "내일 >")
        ),
    );
    hasnt(main_of(&body), "<h1>대시보드</h1>");
    let week = w.main(&format!("/?view=week&at={AT}"));
    has(
        &week,
        format!(
            r#"<div class="head">{}<h1>10/26 월 ~ 11/1 일</h1>{}<a class="pill warn" href="/notes?tag={TRIAGE}&amp;who=all">확인 필요 1</a></div>"#,
            arr("/?view=week&amp;at=2026-10-19", "< 지난 주"),
            arr("/?view=week&amp;at=2026-11-02", "다음 주 >")
        ),
    );
    hasnt(&week, r#"<p class="m"><a href="/day/2026-10-29">"#);
    hasnt(&week, "<h1>대시보드</h1>");
    hasnt(&week, r#"href="/status">시스템"#);
    has(&body, r#"<body class="board">"#);
    for path in ["/".to_owned(), format!("/?view=week&at={AT}"), "/tasks".into(), "/status".into()] {
        assert!(!w.body(&path).contains("한눈에"), "{path}");
    }
}

#[test]
fn views_test_glyphs_in_rows_and_legend() {
    let w = Web::start(board());
    let main = w.main(&format!("/?at={AT}"));
    let legend = concat!(
        r#"<p class="key">기호<b class="open">•</b>할 일<b class="done">×</b>완료<b class="dropped">•</b>취소"#,
        r#"<b class="carried">&gt;</b>밀림<b class="future">&lt;</b>미래로 옮김<b class="event">○</b>일정<b class="note">–</b>노트</p>"#
    );
    // 일간에도 기호 설명이 있다(2026-12-03). 터치 화면은 올려 보는 설명이 안 떠서다
    has(&main, legend);
    has(w.main(&format!("/?view=week&at={AT}")), legend);
    let tasks = card_of(&main, "task");
    in_order(
        &tasks,
        &[
            r#"<h2>할 일 <span class="c">남음 5</span>"#,
            &tick("carried", 3, "어제 둔 일", r#"<span class="badge">10/28부터</span>"#),
            &tick("open", 1, "세 번 민 일", r#"<span class="badge hot">미룸 3번</span>"#),
            &tick("open", 2, "두 번 민 일", r#"<span class="badge">미룸 2번</span>"#),
            &tick("open", 4, "한 번 민 일", r#"<span class="badge">미룸 1번</span>"#),
            &tick("open", 5, "오늘 할 일", r#"<span class="badge">오늘까지</span>"#),
            r#"<details id="done"><summary>완료 1</summary>"#,
        ],
    );
    hasnt(&tasks, r#"data-id="6""#);
    hasnt(&tasks, r#"data-id="8""#);
    // 날짜 없는 일은 일간 목록에서 빠지고, 접힌 줄에 수로 남아 할 일 화면으로 이어진다
    hasnt(&tasks, r#"data-id="9""#);
    has(&main, r#"<a class="chip" href="/tasks">날짜 없는 일 1</a>"#);
    let shut = between(&tasks, r#"<details id="done"><summary>완료 1</summary>"#, "</details>").unwrap();
    assert_eq!(shut, format!(r#"<ul class="log">{}</ul>"#, tick("done", 7, "완료한 일", r#"<span class="badge">08:33</span>"#)));
    hasnt(&tasks, r#"<span class="g">"#);
    for path in [format!("/?at={AT}"), format!("/?view=week&at={AT}"), format!("/?view=month&at={AT}"), format!("/search?q={WORD}")] {
        let got = w.main(&path);
        let numbered = got.match_indices(r#"value=""#).any(|(i, _)| got[i + 7..].starts_with(|c: char| c.is_ascii_digit()));
        assert!(!got.contains("<ol") && !numbered, "{path}");
    }
}

/// 맨 위 칩은 사용자가 정할 것(결정 대기)만 센다. 보류, 막힘, 검토, 만료는 /bots 에서만 본다.
#[test]
fn top_chip_counts_only_decisions() {
    let w = |id: i64, stage: &str, props: Value| json!({"id": id, "title": "일", "stage": stage, "props": props});
    let work = json!({"now": [w(1, "doing", json!({}))], "check": [
        w(2, "blocked", json!({"kind": "decision"})), w(3, "blocked", json!({"kind": "decision"})),
        w(4, "blocked", json!({"kind": "hold"})), w(5, "blocked", json!({"blocked_on": "키 없음"})),
        w(6, "review", json!({"pr": "https://example.test/pull/9"})), w(7, "expired", json!({})), w(8, "done", json!({}))]});
    let main = Web::start(board().set("/work/now", work)).main("/");
    has(
        between(&main, r#"<p class="fold attn" aria-label="확인할 것">"#, "</p>").unwrap(),
        r#"<a class="pill warn" href="/bots">결정 대기 2</a>"#,
    );
    let none = json!({"now": [], "check": [w(4, "blocked", json!({"kind": "hold"})), w(6, "review", json!({}))]});
    hasnt(Web::start(board().set("/work/now", none)).main("/"), r#"href="/bots">결정 대기"#);
}

#[test]
fn views_test_carry_badge_thresholds() {
    let tasks = card_of(&vmain(&format!("/?at={AT}"), board()), "task");
    has(&tasks, tick("open", 4, "한 번 민 일", r#"<span class="badge">미룸 1번</span>"#));
    has(&tasks, tick("open", 2, "두 번 민 일", r#"<span class="badge">미룸 2번</span>"#));
    has(&tasks, tick("open", 1, "세 번 민 일", r#"<span class="badge hot">미룸 3번</span>"#));
    has(&tasks, tick("carried", 3, "어제 둔 일", r#"<span class="badge">10/28부터</span>"#));
    assert_eq!(tasks.matches("badge hot").count(), 1);
    let carried: Vec<String> =
        between_all(&tasks, r#"<li class="carried""#, "</li>").iter().map(|r| format!(r#"<li class="carried"{r}</li>"#)).collect();
    assert_eq!(carried.len(), 1);
    for row in &carried {
        assert!(!row.contains("밀림") && !row.contains("late"), "밀림 칩은 없다: {row}");
    }
    let stuck = with(&p29(), json!({"tasks": [ptask(40, "오래 밀린 일", "2026-10-27", json!({"moves": 3}))]}));
    let tasks = card_of(&vmain(&format!("/?at={AT}"), board().set(DAY_PATH, stuck)), "task");
    has(&tasks, tick_li("carried", 40, "오래 밀린 일", r#"<span class="badge hot">미룸 3번 | 10/27부터</span>"#));
    let again = period(
        "2026-10-26",
        Some("2026-11-01"),
        Some(AT),
        json!({"tasks": [ptask(41, "다시 잡은 일", "2026-10-31", json!({"moves": 1, "left": left(&[(AT, "2026-10-31")])}))]}),
    );
    let days = day_cards(&vmain(&format!("/?view=week&at={AT}"), board().set(WEEK_PATH, again)));
    has(&days["10/29"], task_li("future", "&lt;", 41, "다시 잡은 일", r#"<span class="badge to">10/31로</span>"#));
    has(&days["10/31"], task_li("open", "•", 41, "다시 잡은 일", r#"<span class="badge">미룸 1번</span>"#));
}

#[test]
fn views_test_done_row_struck_and_muted() {
    let w = Web::start(board());
    let body = w.page(&format!("/?at={AT}"));
    has(card_of(&main_of(&body), "task"), tick("done", 7, "완료한 일", r#"<span class="badge">08:33</span>"#));
    has(&body, "li.done>:nth-child(2){text-decoration:line-through}");
    has(&body, ".m,.done{color:var(--text-2)}");
    let month = card_of(&w.main(&format!("/?view=month&at={AT}")), "task");
    has(&month, task_li("done", "×", 10, "화요일 완료한 일", r#"<span class="badge">10/27</span>"#));
}

#[test]
fn views_test_future_row_month_word() {
    let today = card_of(&vmain(&format!("/?at={AT}"), board()), "task");
    hasnt(&today, "다음 달로 민 일");
    hasnt(&today, "내일로 민 일");
    let later = board().set(DAY_PATH, with(&p29(), json!({"today": "2026-10-30"})));
    let tasks = card_of(&vmain(&format!("/?at={AT}"), later), "task");
    has(&tasks, tick("future", 6, "다음 달로 민 일", r#"<span class="badge to">11월로</span>"#));
    has(&tasks, tick("future", 8, "내일로 민 일", r#"<span class="badge to">10/30로</span>"#));
    let december = with(
        &p29(),
        json!({"today": "2026-10-30",
        "tasks": [ptask(6, "해 넘겨 민 일", "2027-01-04", json!({"moves": 1, "left": left(&[(AT, "2027-01-04")])}))]}),
    );
    has(card_of(&vmain(&format!("/?at={AT}"), board().set(DAY_PATH, december)), "task"), r#"<span class="badge to">1월로</span>"#);
}

#[test]
fn views_test_done_later_names_the_day() {
    let late = json!([
        ptask(15, "늦게 완료한 일", DAY27, json!({"status": "done", "done_at": format!("{AT}T08:33:00+09:00"), "moves": 3})),
        ptask(
            16,
            "옮긴 뒤 완료한 일",
            "2026-10-28",
            json!({"status": "done", "done_at": format!("{AT}T09:00:00+09:00"), "moves": 1,
            "left": left(&[(DAY27, "2026-10-28")])})
        )
    ]);
    let day =
        card_of(&vmain(&format!("/?at={DAY27}"), board().set(P27_PATH, period(DAY27, None, Some(AT), json!({"tasks": late})))), "task");
    has(&day, tick_li("carried", 15, "늦게 완료한 일", r#"<span class="badge hot">미룸 3번 | -&gt; 10-29</span>"#));
    has(&day, tick("future", 16, "옮긴 뒤 완료한 일", r#"<span class="badge to">10/28로</span>"#));
    let week = board().set(WEEK_PATH, period("2026-10-26", Some("2026-11-01"), Some(AT), json!({"tasks": late})));
    let days = day_cards(&vmain(&format!("/?view=week&at={AT}"), week));
    has(&days["10/28"], task_li("carried", "&gt;", 16, "옮긴 뒤 완료한 일", r#"<span class="badge">미룸 1번 | -&gt; 10-29</span>"#));
    has(&days["10/29"], task_li("done", "×", 15, "늦게 완료한 일", r#"<span class="badge">08:33</span>"#));
}

#[test]
fn views_test_event_and_note_rows() {
    let mut events = vec![pevent(29, "아침 회의", AT, "09:00:00")];
    events.extend(p29()["events"].as_array().unwrap().iter().cloned());
    let three = || board().set(DAY_PATH, with(&p29(), json!({"events": events})));
    let main = vmain_at(&format!("/?at={AT}"), three(), &hour(12));
    let ev = card_of(&main, "event");
    in_order(
        &ev,
        &[
            &more("일정", "3", "/events"),
            &li("event", "○", r#"<a href="/item/30">종일 휴가</a>"#, NO_BADGE, "", None),
            &li("event past", "○", r#"<a href="/item/29">아침 회의</a>"#, NO_BADGE, r#"<span class="tm">09:00</span>"#, None),
            &li(
                "event",
                "○",
                r#"<a href="/item/31">치과</a>"#,
                r#"<span class="badge next">다음</span>"#,
                r#"<span class="tm">15:00</span>"#,
                None,
            ),
        ],
    );
    assert_eq!(ev.matches("다음").count(), 1);
    in_order(
        &main,
        &[
            r#"<div class="head">"#,
            r#"<p class="soon"><span class="tm">15:00</span><a href="/item/31">치과</a></p>"#,
            r#"<div class="bar">"#,
        ],
    );
    let late = vmain_at(&format!("/?at={AT}"), three(), &hour(16));
    has(&late, r#"<p class="soon"><span class="tm">종일</span><a href="/item/30">종일 휴가</a></p>"#);
    has(
        card_of(&late, "event"),
        li("event", "○", r#"<a href="/item/30">종일 휴가</a>"#, r#"<span class="badge next">다음</span>"#, "", None),
    );
    has(
        card_of(&late, "event"),
        li("event past", "○", r#"<a href="/item/31">치과</a>"#, NO_BADGE, r#"<span class="tm">15:00</span>"#, None),
    );
    let gone = vmain(&format!("/?at={AT}"), board().set(DAY_PATH, with(&p29(), json!({"today": "2026-10-30"}))));
    hasnt(&gone, r#"class="soon""#);
    hasnt(card_of(&gone, "event"), "다음");
    assert_eq!(card_of(&gone, "event").matches(r#"<li class="event past">"#).count(), 2);
    let empty = vmain(&format!("/?at={AT}"), board().set(DAY_PATH, with(&p29(), json!({"events": []}))));
    let form = Calls::new().ok("pages.ev_form", json!([AT, p29()["today"]]));
    has(&empty, format!(r#"<section class="card event">{}<p class="m">일정이 없어요</p></section>"#, more("일정", "0", "/events")));
    has(between(&empty, r#"<div class="qadd""#, r#"<div class="grid"#).unwrap(), form.as_str().unwrap());
    hasnt(&empty, r#"class="soon""#);
    hasnt(&main, r#"class="card note""#);
    has(&main, r#"<a class="chip" href="/notes">노트 오늘 2</a>"#);
    hasnt(&main, "아침 회고");
    hasnt(&main, "회의 메모");
}

#[test]
fn views_test_day_note_card_caps_rows() {
    let many: Vec<Value> = (0..32).map(|n| pnote(100 + n, &format!("메모 {n}"), json!(["메모"]), AT)).collect();
    let main = vmain(&format!("/?at={AT}"), board().set(DAY_PATH, with(&p29(), json!({"notes": many, "notes_total": 32}))));
    hasnt(&main, r#"class="card note""#);
    has(&main, r#"<a class="chip" href="/notes">노트 오늘 32</a>"#);
    hasnt(&main, r#"href="/item/100""#);
    hasnt(&main, "외 ");
    let ten = vmain(&format!("/?at={AT}"), board().set(DAY_PATH, with(&p29(), json!({"notes": many[..10], "notes_total": 10}))));
    has(&ten, r#"<a class="chip" href="/notes">노트 오늘 10</a>"#);
    hasnt(&ten, "외 ");
}

#[test]
fn views_test_view_switch_is_links() {
    let w = Web::start(board());
    let all = ["/", "/?view=week", "/?view=month"];
    for (path, on) in [
        ("/".to_owned(), "/"),
        (format!("/?view=day&at={AT}"), "/"),
        (format!("/?view=week&at={AT}"), "/?view=week"),
        (format!("/?view=month&at={AT}"), "/?view=month"),
    ] {
        let (code, body) = w.get(&path);
        assert_eq!(code, 200, "{path}");
        let s = seg(&body);
        assert_eq!(attr_all(s, r#"<a href=""#), all, "{path}");
        assert_eq!(link_texts(s), ["일간", "주간", "월간"], "{path}");
        assert_eq!(on_hrefs(s), [on], "{path}");
        assert!(!s.contains("<button") && !s.contains(r#"method="post""#), "{path}");
        assert!(!main_of(&body).contains(r#"method="post""#), "{path}");
    }
    for path in ["/?view=year".to_owned(), format!("/?view=year&at={AT}"), "/?view=Week".into()] {
        let (code, body) = w.get(&path);
        assert_eq!(code, 404, "{path}");
        has(&body, "없는 페이지예요");
    }
}

#[test]
fn views_test_moved_day_words_and_other_period() {
    let (far, near) = ("/period?from=2026-10-15&to=2026-10-15", "/period?from=2026-10-30&to=2026-10-30");
    let week = "/period?from=2026-11-02&to=2026-11-08";
    let w = Web::start(
        board()
            .set(far, period("2026-10-15", None, Some(AT), json!({})))
            .set(near, period("2026-10-30", None, Some(AT), json!({})))
            .set(week, period("2026-11-02", Some("2026-11-08"), Some(AT), json!({}))),
    );
    let far_body = w.body("/?view=day&at=2026-10-15");
    has(&far_body, arr("/?view=day&amp;at=2026-10-14", "< 전날"));
    has(&far_body, arr("/?view=day&amp;at=2026-10-16", "다음 날 >"));
    assert_eq!(on_hrefs(seg(&far_body)), ["/?view=day&amp;at=2026-10-15"]);
    let near_body = w.body("/?view=day&at=2026-10-30");
    has(&near_body, arr("/?view=day&amp;at=2026-10-29", "< 오늘"));
    has(&near_body, arr("/?view=day&amp;at=2026-10-31", "다음 날 >"));
    let week_body = w.body("/?view=week&at=2026-11-02");
    let s = seg(&week_body);
    has(s, r#"href="/?view=day&amp;at=2026-11-02""#);
    hasnt(s, format!(r#"href="/?view=day&amp;at={AT}""#));
    has(&week_body, r#"<a href="/?view=day&amp;at=2026-11-02">월 <span class="c">11/2</span></a>"#);
}

#[test]
fn views_test_period_arrows() {
    let month_jan = "/period?from=2026-01-01&to=2026-01-31";
    let w = Web::start(board().set(month_jan, period("2026-01-01", Some("2026-01-31"), Some(AT), json!({}))));
    let (code, body) = w.get(&format!("/?at={AT}"));
    assert_eq!(code, 200);
    hasnt(&body, r#"<div class="period">"#);
    // 제목은 /day 로 가지 않는다(같은 날이 한 화면)
    has(
        &body,
        format!(
            r#"<div class="head">{}<h1>10월 29일 목요일</h1>{}</div>"#,
            arr("/?view=day&amp;at=2026-10-28", "< 어제"),
            arr("/?view=day&amp;at=2026-10-30", "내일 >")
        ),
    );
    let now = r#"<a class="arr now" href="/?view=month">오늘</a>"#;
    let cases = [
        (
            format!("/?view=week&at={AT}"),
            ("/?view=week&amp;at=2026-10-19", "< 지난 주"),
            "10/26 월 ~ 11/1 일",
            ("/?view=week&amp;at=2026-11-02", "다음 주 >"),
            "",
        ),
        (
            format!("/?view=month&at={AT}"),
            ("/?view=month&amp;at=2026-09-01", "< 9월"),
            "2026년 10월",
            ("/?view=month&amp;at=2026-11-01", "11월 >"),
            "",
        ),
        (
            "/?view=month&at=2026-01-15".to_owned(),
            ("/?view=month&amp;at=2025-12-01", "< 12월"),
            "2026년 1월",
            ("/?view=month&amp;at=2026-02-01", "2월 >"),
            now,
        ),
    ];
    for (path, back, label, fwd, today) in &cases {
        let (code, body) = w.get(path);
        assert_eq!(code, 200, "{path}");
        assert!(!body.contains(r#"<div class="period">"#), "{path}");
        has(
            &body,
            format!(
                r#"<div class="head">{}<h1>{label}</h1>{}{today}<a class="pill warn" href="/notes?tag={TRIAGE}&amp;who=all">확인 필요 1</a></div>"#,
                arr(back.0, back.1),
                arr(fwd.0, fwd.1)
            ),
        );
    }
    w.clear();
    for path in
        ["/?at=2026-02-30", "/?at=x", "/?view=week&at=20261029", "/?at=2026-10-29T00:00", "/?at=0001-01-01", "/?view=month&at=9999-12-15"]
    {
        let (code, body) = w.get(path);
        assert_eq!(code, 404, "{path}");
        has(&body, "없는 페이지예요");
    }
    assert_eq!(w.seen().iter().filter(|p| p.starts_with("/period")).count(), 0);
}

/// `re.findall(r'<section class="card (day[^"]*)"><h2><a href="[^"]*">(.) <span class="c">([^<]*)</span>', main)`.
fn week_heads(main: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for s in main.split(r#"<section class="card "#).skip(1) {
        let Some(cls) = s.strip_prefix("day").map(|_| &s[..s.find('"').unwrap()]) else { continue };
        let Some(r) = s[cls.len()..].strip_prefix(r#""><h2><a href=""#) else { continue };
        let Some(r) = r[r.find('"').unwrap()..].strip_prefix(r#"">"#) else { continue };
        let mut cs = r.chars();
        let w = cs.next().unwrap();
        let Some(r) = cs.as_str().strip_prefix(r#" <span class="c">"#) else { continue };
        let c = &r[..r.find('<').unwrap()];
        if r[c.len()..].starts_with("</span>") {
            out.push((cls.to_owned(), w.to_string(), c.to_owned()));
        }
    }
    out
}

#[test]
fn views_test_week_seven_days_today_marked() {
    let main = vmain(&format!("/?view=week&at={AT}"), board());
    has(&main, r#"<div class="grid week">"#);
    has(
        &main,
        r#"<h2><a href="/?view=day&amp;at=2026-10-26">월 <span class="c">10/26</span></a><span class="tally">일정 1 | 할 일 1</span></h2>"#,
    );
    let want = [
        ("day past", "월", "10/26"),
        ("day past", "화", "10/27"),
        ("day past", "수", "10/28"),
        ("day today", "목", "10/29 오늘"),
        ("day", "금", "10/30"),
        ("day empty", "토", "10/31"),
        ("day empty", "일", "11/1"),
    ];
    let want: Vec<(String, String, String)> = want.iter().map(|(a, b, c)| ((*a).into(), (*b).into(), (*c).into())).collect();
    assert_eq!(week_heads(&main), want);
    has(&main, r#"<span class="tally">할 일 1 | 노트 1</span>"#);
    has(&main, r#"<a href="/?view=day&amp;at=2026-11-01">일 <span class="c">11/1</span></a></h2><p class="m">없어요</p>"#);
    let days = day_cards(&main);
    let moved = |to: &str| task_li("future", "&lt;", 1, "세 번 민 일", &format!(r#"<span class="badge to">{to}로</span>"#));
    in_order(
        &days["10/26"],
        &[&li("event", "○", r#"<a href="/item/32">월요일 회의</a>"#, NO_BADGE, r#"<span class="tm">09:30</span>"#, None), &moved("10/27")],
    );
    in_order(&days["10/27"], &[&moved("10/28"), &task_li("done", "×", 10, "화요일 완료한 일", r#"<span class="badge">10:00</span>"#)]);
    in_order(
        &days["10/28"],
        &[&moved("10/29"), &li("note", "–", r#"<a href="/item/43">수요일 메모</a>"#, NO_BADGE, r#"<span class="typ">메모</span>"#, None)],
    );
    in_order(
        &days["10/29"],
        &[
            &li("event", "○", r#"<a href="/item/31">치과</a>"#, NO_BADGE, r#"<span class="tm">15:00</span>"#, None),
            &task_li("open", "•", 1, "세 번 민 일", r#"<span class="badge hot">미룸 3번</span>"#),
        ],
    );
    has(&days["10/30"], task_li("open", "•", 11, "금요일 할 일", r#"<span class="badge">10/30</span>"#));
    hasnt(&main, "날짜 없는 일");
}

#[test]
fn views_test_day_shows_that_days_reflection() {
    let note = |id: i64, title: &str, tags: Value, body: &str| json!({"id": id, "title": title, "body": body, "tags": tags, "day": AT, "body_cut": false});
    let record = json!({"notes": [note(81, &format!("회고 {AT}"), json!(["회고"]), "- 오늘은 잘 걸었다"), note(82, "장보기 메모", json!(["메모"]), "우유")],
                        "changes": [], "changes_total": 0});
    let main = vmain(&format!("/?at={AT}"), board().set(format!("/day?date={AT}"), record.clone()));
    let start = main.find(r#"<section class="card note""#).unwrap();
    let shown = &main[start..start + main[start..].find("</section>").unwrap() + "</section>".len()];
    has(shown, "<h2>회고");
    has(shown, r#"href="/retro""#);
    has(shown, r#"href="/item/81""#);
    // 본문은 접혀 있다. 제목만 보인다
    has(shown, r#"<li class="rt"><a href="/item/81">"#);
    has(shown, r#"</a><details id="retro-81"><summary>본문</summary><div class="md">"#);
    hasnt(shown, "<details open");
    has(shown, "오늘은 잘 걸었다");
    hasnt(&main, "장보기 메모");
    let main = vmain(&format!("/?at={AT}"), board().set(format!("/day?date={AT}"), with(&record, json!({"notes": [record["notes"][1]]}))));
    hasnt(&main, r#"class="card note""#);
}

#[test]
fn views_test_week_shows_reflections_among_daily_notes() {
    let notes = json!([pnote(81, &format!("회고 {AT}"), json!(["회고"]), AT), pnote(82, &format!("끼니 {AT}"), json!(["끼니"]), AT)]);
    let days = day_cards(&vmain(&format!("/?view=week&at={AT}"), board().set(WEEK_PATH, with(&p_week(), json!({"notes": notes})))));
    has(&days["10/29"], r#"<a href="/item/81">회고</a>"#);
    hasnt(&days["10/29"], "/item/82");
}

/// `[status] hide_retro_titles` 를 켜면 대시보드는 회고 제목 대신 「회고」만 보인다. `/retro` 와 글 페이지는 그대로다.
#[test]
fn views_test_hide_retro_titles_shows_only_the_word() {
    const TITLE: &str = "속상했던 하루";
    let note = json!({"id": 81, "title": TITLE, "body": "- 오늘은 잘 걸었다", "tags": ["회고"], "day": AT, "body_cut": false});
    let memo = pnote(82, "장보기 메모", json!(["메모"]), AT);
    let record = json!({"notes": [note], "changes": [], "changes_total": 0});
    let week = with(&p_week(), json!({"notes": [pnote(81, TITLE, json!(["회고"]), AT), memo]}));
    let routes = || board().set(format!("/day?date={AT}"), record.clone()).set(WEEK_PATH, week.clone());
    let (day, wk) = (format!("/?at={AT}"), format!("/?view=week&at={AT}"));
    // 값이 없거나 false 면 제목이 보인다
    for off in [None, Some(json!(false))] {
        let w = Web::with(routes(), Opts { hide_retro: off, ..Opts::default() });
        has(w.main(&day), format!(r#"<li class="rt"><a href="/item/81">{TITLE}</a>"#));
        has(&day_cards(&w.main(&wk))["10/29"], format!(r#"<a href="/item/81">{TITLE}</a>"#));
    }
    // true 면 가린다. false 가 아닌 잘못 적은 값도 가리는 쪽이다
    for on in [json!(true), json!("true"), json!(1)] {
        let w = Web::with(routes(), Opts { hide_retro: Some(on), ..Opts::default() });
        let main = w.main(&day);
        hasnt(&main, TITLE);
        // 글로 가는 길과 접힌 본문은 남는다
        has(&main, r#"<li class="rt"><a href="/item/81">회고</a><details id="retro-81"><summary>본문</summary>"#);
        let days = day_cards(&w.main(&wk));
        hasnt(&days["10/29"], TITLE);
        has(&days["10/29"], r#"<a href="/item/81">회고</a>"#);
        // 회고가 아닌 노트의 제목은 그대로다
        has(&days["10/29"], r#"<a href="/item/82">장보기 메모</a>"#);
    }
}

#[test]
fn views_test_week_folds_done_and_hides_daily_notes() {
    let pw = p_week();
    let mut tasks = pw["tasks"].as_array().unwrap().clone();
    tasks.push(ptask(12, "토요일 완료한 일", "2026-10-31", json!({"status": "done", "done_at": "2026-10-31T09:00:00+09:00"})));
    tasks.push(ptask(13, "월요일에 둔 일", "2026-10-26", json!({})));
    let mut notes = pw["notes"].as_array().unwrap().clone();
    notes.extend([
        pnote(90, "끼니 2026-10-28", json!(["끼니"]), "2026-10-28"),
        pnote(91, "루틴 2026-10-28", json!(["루틴"]), "2026-10-28"),
        pnote(92, "끼니 고민", json!(["끼니"]), "2026-10-28"),
    ]);
    let w = Web::start(board().set(WEEK_PATH, with(&pw, json!({"tasks": tasks, "notes": notes}))));
    let main = w.main(&format!("/?view=week&at={AT}"));
    let days = day_cards(&main);
    let done = task_li("done", "×", 10, "화요일 완료한 일", r#"<span class="badge">10:00</span>"#);
    has(&days["10/27"], format!(r#"<details id="done-2026-10-27"><summary>완료 1</summary><ul class="log">{done}</ul></details>"#));
    hasnt(days["10/27"].split("<details").next().unwrap(), "화요일 완료한 일");
    has(&days["10/31"], r#"<details id="done-2026-10-31"><summary>완료 1</summary>"#);
    hasnt(&days["10/31"], "없어요"); // 완료한 일만 있는 날은 비어 있지 않다
    // 오늘 칸의 밀린 일은 맨 위 한 줄로 접힌다. 원래 날 칸에는 그대로 보인다
    let late = task_li("carried", "&gt;", 13, "월요일에 둔 일", r#"<span class="badge">10/26부터</span>"#);
    has(
        &days["10/29"],
        format!(r#"<details class="carry" id="late-2026-10-29"><summary>밀림 1</summary><ul class="log">{late}</ul></details>"#),
    );
    hasnt(days["10/29"].split("</details>").nth(1).unwrap(), "월요일에 둔 일");
    has(&days["10/26"], "월요일에 둔 일");
    hasnt(&days["10/26"], "late-");
    hasnt(&days["10/28"], "끼니 2026-10-28"); // 틀 이름과 날짜뿐인 제목은 그날 일간에서 본다
    hasnt(&days["10/28"], "루틴 2026-10-28");
    has(&days["10/28"], r#"<a href="/item/92">끼니 고민</a>"#); // 직접 쓴 제목은 남는다
    has(&days["10/28"], r#"<a href="/item/43">수요일 메모</a>"#);
    has(&main, r#"<span class="tally">할 일 1 | 노트 2</span>"#); // 수는 보이는 줄과 맞는다
}

/// 봇 작업일지가 많은 날 노트를 다 펼치면 칸이 수천 px 로 늘어난다(2026-11-09, 하루 77개). 완료처럼 접는다.
#[test]
fn views_test_week_folds_notes() {
    let pw = p_week();
    let mut notes = pw["notes"].as_array().unwrap().clone();
    notes.push(pnote(93, "토요일 메모", json!(["메모"]), "2026-10-31"));
    let main = vmain(&format!("/?view=week&at={AT}"), board().set(WEEK_PATH, with(&pw, json!({"notes": notes}))));
    let days = day_cards(&main);
    let note = li("note", "–", r#"<a href="/item/43">수요일 메모</a>"#, NO_BADGE, r#"<span class="typ">메모</span>"#, None);
    has(&days["10/28"], format!(r#"<details id="notes-2026-10-28"><summary>노트 1</summary><ul class="log">{note}</ul></details>"#));
    hasnt(days["10/28"].split("<details").next().unwrap(), "수요일 메모");
    has(&days["10/31"], r#"<details id="notes-2026-10-31"><summary>노트 1</summary>"#);
    hasnt(&days["10/31"], "없어요"); // 노트만 있는 날은 비어 있지 않다
}

/// 월간 「이달 할 일」도 일간·주간처럼 완료를 접는다(2026-11-09, 완료 60여 건이 다 펼쳐졌다).
#[test]
fn views_test_month_folds_done_tasks() {
    let tasks = card_of(&vmain(&format!("/?view=month&at={AT}"), board()), "task");
    has(&tasks, r#"<details id="done"><summary>완료 1</summary><ul class="log">"#);
    hasnt(tasks.split("<details").next().unwrap(), "화요일 완료한 일");
    has(tasks.split("<details").nth(1).unwrap(), "화요일 완료한 일");
    let pm = p_month();
    let done_only = with(&pm, json!({"tasks": [pm["tasks"][2]], "undated": []}));
    let tasks = card_of(&vmain(&format!("/?view=month&at={AT}"), board().set(MONTH_PATH, done_only)), "task");
    hasnt(&tasks, "없어요"); // 완료만 있는 달은 비어 있지 않다
}

#[test]
fn views_test_month_habits_one_line_on_wide_screens() {
    let main = vmain(&format!("/?view=month&at={AT}"), board().set(R_MONTH, month_routines()));
    let whole = between(&main, r#"<table class="habits whole">"#, "</table>").unwrap();
    let first = whole.split("</tr>").next().unwrap();
    // re.findall(r"<th[^>]*>(\d+)</th>", first)
    let days: Vec<&str> = first
        .match_indices("<th")
        .filter_map(|(i, _)| {
            let r = &first[i + 3..];
            let r = &r[r.find('>')? + 1..];
            let n = &r[..r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len())];
            (!n.is_empty() && r[n.len()..].starts_with("</th>")).then_some(n)
        })
        .collect();
    assert_eq!(days, (1..=31).map(|d| d.to_string()).collect::<Vec<_>>());
    assert_eq!(habit_tables(&main).len(), 2); // 좁은 화면의 두 묶음은 그대로다
}

#[test]
fn views_test_error_pages_keep_the_menu() {
    let w = Web::start(board().fail(today_api(), 502, json!({"error": "api_down"})));
    let (code, body) = w.get("/nope");
    assert_eq!(code, 404);
    has(&body, "<title>없는 페이지 - Engram</title>");
    has(&body, r#"<body class="board">"#);
    has(&body, r#"class="tabs""#);
    let (code, body) = w.get("/tasks");
    assert_eq!(code, 502);
    has(&body, "<title>연결할 수 없어요 - Engram</title>");
    has(&body, r#"<body class="board">"#);
    has(&body, r#"백업과 DB 상태는 <a href="/status">시스템</a>에서 봐요."#);
    has(&body, r#"<p class="unread" role="status">서버가 응답하지 않아요. <a href="">다시 시도</a></p>"#);
}

#[test]
fn views_test_search_rows_say_when() {
    let base = json!({"excerpt": "", "tags": [], "status": "todo", "starts_at": null});
    let rows = json!([
        with(&base, json!({"id": 1, "kind": "task", "title": "내년 일", "day": "2027-11-01"})),
        with(&base, json!({"id": 2, "kind": "task", "title": "올해 일", "day": "2026-11-05"})),
        with(&base, json!({"id": 3, "kind": "task", "title": "날짜 없는 일", "day": null})),
        with(&base, json!({"id": 4, "kind": "note", "title": "노트", "day": "2026-11-04", "status": "active"})),
        with(
            &base,
            json!({"id": 5, "kind": "event", "title": "내년 일정", "day": "2027-01-05", "starts_at": "15:00:00", "status": "active"})
        )
    ]);
    let page = Calls::new().ok("pages.search_page", json!([rows, "일", "2026-11-04"]));
    let page = page.as_str().unwrap();
    has(page, r#"내년 일</a></span><span class="badge">2027/11/1</span>"#);
    has(page, r#"올해 일</a></span><span class="badge">11/5</span>"#);
    has(page, r#"날짜 없는 일</a></span><span class="badge">날짜 없음</span>"#);
    has(page, r#"노트</a></span><span class="badge">11/4</span>"#);
    has(page, r#"<span class="tm">2027/1/5 15:00</span>"#);
}

#[test]
fn views_test_search_folds_closed_tasks() {
    let base = json!({"excerpt": "", "tags": [], "status": "todo", "starts_at": null, "day": null});
    let rows = json!([
        with(&base, json!({"id": 1, "kind": "task", "title": "끝난 일", "status": "done"})),
        with(&base, json!({"id": 2, "kind": "task", "title": "남은 일"})),
        with(&base, json!({"id": 3, "kind": "task", "title": "취소한 일", "status": "cancelled"})),
        with(&base, json!({"id": 4, "kind": "note", "title": "노트", "status": "active"}))
    ]);
    let page = Calls::new().ok("pages.search_page", json!([rows, "일", "2026-11-04"]));
    let page = page.as_str().unwrap();
    has(page, r#"<span class="c">4개</span>"#);
    let (open, shut) = page.split_once(r#"<details id="done"><summary>완료 1 | 취소 1</summary>"#).unwrap();
    for word in ["남은 일", "노트"] {
        has(open, word);
        hasnt(shut, word);
    }
    for word in ["끝난 일", "취소한 일"] {
        has(shut, word);
        hasnt(open, word);
    }
    // 끝난 일만 찾았으면 「결과가 없어요」 없이 접힌 칸만, 끝난 일이 없으면 접힌 칸이 없다
    let only = Calls::new().ok("pages.search_page", json!([[rows[0]], "일", "2026-11-04"]));
    has(only.as_str().unwrap(), "<summary>완료 1</summary>");
    hasnt(only.as_str().unwrap(), "검색 결과가 없어요");
    let none = Calls::new().ok("pages.search_page", json!([[rows[1]], "일", "2026-11-04"]));
    hasnt(none.as_str().unwrap(), r#"<details id="done""#);
}

#[test]
fn views_test_closed_changes_card_shows_it_opens() {
    let css = Calls::new().ok("pages.const", json!(["CSS"]));
    let css = css.as_str().unwrap();
    has(css, r#".card.changes>details>summary::after{content:"";"#);
    has(css, ".card.changes>details[open]>summary::after{transform:rotate(45deg)}");
}

/// `re.findall(r'<li(?: class="([^"]*)")?><a href="[^"]*"><span class="d">(\d+)</span><span class="w">(.)</span><span>(.*?)</span></a></li>', dates)`.
fn date_rows(dates: &str) -> Vec<(String, i64, String, String)> {
    let mut out = Vec::new();
    for s in dates.split("<li").skip(1) {
        let (cls, r) = match s.strip_prefix(r#" class=""#) {
            Some(c) => (&c[..c.find('"').unwrap()], &c[c.find('"').unwrap() + 1..]),
            None => ("", s),
        };
        let Some(r) = r.strip_prefix(r#"><a href=""#) else { continue };
        let Some(r) = r[r.find('"').unwrap()..].strip_prefix(r#""><span class="d">"#) else { continue };
        let d = &r[..r.find(|c: char| !c.is_ascii_digit()).unwrap()];
        let Some(r) = r[d.len()..].strip_prefix(r#"</span><span class="w">"#) else { continue };
        let mut cs = r.chars();
        let w = cs.next().unwrap();
        let Some(r) = cs.as_str().strip_prefix("</span><span>") else { continue };
        let Some(end) = r.find("</span></a></li>") else { continue };
        out.push((cls.to_owned(), d.parse().unwrap(), w.to_string(), r[..end].to_owned()));
    }
    out
}

#[test]
fn views_test_month_dates_card() {
    let main = vmain(&format!("/?view=month&at={AT}"), board());
    has(&main, r#"<div class="grid month">"#);
    let dates = card_of(&main, "event");
    has(&dates, r#"<h2>날짜 <span class="c">일정 3</span></h2>"#);
    let rows = date_rows(&dates);
    has(&dates, r#"href="/?view=day&amp;at=2026-10-03""#);
    assert_eq!(rows.iter().map(|r| r.1).collect::<Vec<_>>(), (1..=31).collect::<Vec<_>>());
    let with_cls = |c: &str| rows.iter().filter(|r| r.0.split_whitespace().any(|x| x == c)).map(|r| r.1).collect::<Vec<_>>();
    assert_eq!(with_cls("we"), [3, 4, 10, 11, 17, 18, 24, 25, 31]);
    assert_eq!(with_cls("today"), [29]);
    assert_eq!(rows.iter().filter(|r| !r.0.split_whitespace().any(|x| x == "blank")).map(|r| r.1).collect::<Vec<_>>(), [3, 29]);
    assert_eq!(rows[2].2, "토");
    assert_eq!(rows[2].3, r#"<span class="dln">○ 개천절</span>"#);
    assert_eq!(
        rows[28].3,
        r#"<span class="dln">○ 종일 휴가</span><span class="dln">○ <span class="tm">15:00</span>치과 | 오늘</span></span><span class="n">할 일 1"#,
        "일정마다 한 줄, 날짜 줄 끝에 그날 남은 할 일 수"
    );
    has(&dates, r#"</ul><details id="blank-days"><summary>빈 날도 보기</summary></details>"#);
    let tasks = card_of(&main, "task");
    in_order(
        &tasks,
        &[
            r#"<h2>이달 할 일 <span class="c">남음 2</span>"#,
            &task_li("open", "•", 1, "세 번 민 일", r#"<span class="badge hot">미룸 3번</span>"#),
            &task_li("open", "•", 9, "날짜 없는 일", NO_BADGE),
            &task_li("future", "&lt;", 6, "다음 달로 민 일", r#"<span class="badge to">11월로</span>"#),
        ],
    );
    let notes = card_of(&main, "note");
    in_order(
        &notes,
        &[
            r#"<h2>이달 노트 <span class="c">9</span>"#,
            // 줄마다 그 태그의 노트 목록으로 간다
            &li("note", "–", &format!(r#"<a href="/notes?tag={RETRO}">회고</a>"#), r#"<span class="badge">3</span>"#, "", None),
            r#">메모</a></span><span class="badge">5</span></li>"#,
        ],
    );
    hasnt(&notes, "지식");
    hasnt(&notes, "확인필요");
}

#[test]
fn views_test_month_end_callout() {
    let callout = r#"<div class="callout">이번 달 할 일이 2건 남았어요.</div>"#;
    let pm = p_month();
    let done_only = with(
        &pm,
        json!({"tasks": pm["tasks"].as_array().unwrap().iter().filter(|t| t["status"] == "done").collect::<Vec<_>>(), "undated": []}),
    );
    for (today, got, want) in [(AT, &pm, true), ("2026-10-31", &pm, true), ("2026-10-28", &pm, false), (AT, &done_only, false)] {
        let tasks = card_of(&vmain(&format!("/?view=month&at={AT}"), board().set(MONTH_PATH, with(got, json!({"today": today})))), "task");
        assert_eq!(tasks.contains(callout), want, "{today} {tasks}");
    }
    let november = "/period?from=2026-11-01&to=2026-11-30";
    let main = vmain("/?view=month&at=2026-11-05", board().set(november, with(&pm, json!({"from": "2026-11-01", "to": "2026-11-30"}))));
    hasnt(&main, "callout");
}

/// `re.findall(r'<a class="[^"]*" href="(?!/tasks|/events)[^"]*">.*?</a>', tiles)`.
fn other_tiles(tiles: &str) -> Vec<String> {
    let mut out = Vec::new();
    for s in tiles.split(r#"<a class=""#).skip(1) {
        let Some(r) = s[s.find('"').unwrap()..].strip_prefix(r#"" href=""#) else { continue };
        if r.starts_with("/tasks") || r.starts_with("/events") {
            continue;
        }
        let Some(r2) = r[r.find('"').unwrap()..].strip_prefix(r#"">"#) else { continue };
        let Some(end) = r2.find("</a>") else { continue };
        let whole = &s[..s.len() - r2.len() + end + 4];
        out.push(format!(r#"<a class="{whole}"#));
    }
    out
}

#[test]
fn views_test_tiles_follow_period() {
    let w = Web::start(board().set("/period?from=2026-11-02&to=2026-11-08", period("2026-11-02", Some("2026-11-08"), Some(AT), json!({}))));
    hasnt(w.main(&format!("/?at={AT}")), r#"<div class="tiles">"#);
    let day = view_data(&p29(), json!({}));
    let mut c = Calls::new();
    assert_eq!(c.ok("pages.task_tile", json!([day])), json!([6, "밀림 1 | 오늘 완료 1", "hot"]));
    assert_eq!(c.ok("pages.event_tile", json!([day])), json!(["종일", "종일 휴가 외 1", ""]));
    let [week, month, other] = [format!("/?view=week&at={AT}"), format!("/?view=month&at={AT}"), "/?view=week&at=2026-11-05".into()]
        .map(|p| tiles_of(&w.main(&p)));
    has(&week, tile("tile", "/tasks", "할 일", 2, "밀림 0 | 이번 주 완료 1"));
    has(&week, tile("tile", "/events", "일정", "2개", "10/26 월요일 회의 외 1"));
    has(&month, tile("tile", "/tasks", "할 일", 2, "밀림 0 | 이번 달 완료 1"));
    has(&month, tile("tile", "/events", "일정", "3개", "10/3 개천절 외 2"));
    assert_eq!(other_tiles(&week), other_tiles(&month));
    assert_eq!(other_tiles(&week).len(), 4);
    has(&other, tile("tile empty", "/tasks", "할 일", 0, "그 주 없음"));
    has(&other, tile("tile empty", "/events", "일정", 0, "그 주 없음"));
}

#[test]
fn views_test_search_box_and_page() {
    let w = Web::start(board());
    let day = w.main(&format!("/?at={AT}"));
    let find =
        format!(r#"<details class="find"><summary aria-label="검색">{}</summary><form method="get" action="/search">"#, icon("search"));
    has(
        &day,
        format!(
            r#"{find}<input type="search" name="q" value="" maxlength="200" placeholder="할 일, 노트, 일정 검색" aria-label="검색"></form></details>"#
        ),
    );
    for view in ["week", "month"] {
        // 세 보기 모두 같은 접힌 「검색」
        let main = w.main(&format!("/?view={view}&at={AT}"));
        let bar = between(&main, r#"<div class="bar">"#, "</div>").unwrap();
        assert!(bar.starts_with(&find), "{bar}");
    }
    w.clear();
    assert_eq!(w.get("/search").0, 200);
    let main = w.main("/search");
    has(&main, r#"<form method="get" action="/search">"#);
    hasnt(&main, "검색 결과가 없어요");
    assert_eq!(w.seen().iter().filter(|p| p.starts_with("/items")).count(), 0);
    let (code, body) = w.get(&format!("/search?q={WORD}"));
    assert_eq!(code, 200);
    assert!(w.seen().contains(&format!("/items?kind=all&q={WORD}&limit=51")));
    has(&body, nav_top().replace(r#"class="on" aria-current="page""#, r#"class="""#)); // 검색은 메뉴 칸이 아니라 불이 없다
    let main = main_of(&body);
    has(&main, r#"<input type="search" name="q" value="찾기표지""#);
    hasnt(&main, r#"<div class="seg">"#);
    let day = Calls::new().ok("pages.year_md", json!([AT, now_day()])); // 올해가 아니면 연도가 붙는다
    let day = day.as_str().unwrap();
    let when = format!(r#"<span class="badge">{day}</span>"#);
    in_order(
        &main,
        &[
            &li("open", "•", r#"<a href="/item/70">찾기표지 할 일</a>"#, &when, "", None),
            &li(
                "event",
                "○",
                r#"<a href="/item/72">찾기표지 일정</a>"#,
                NO_BADGE,
                &format!(r#"<span class="tm">{day} 11:00</span>"#),
                None,
            ),
            &li(
                "note",
                "–",
                r#"<a href="/item/73">찾기표지 노트</a><span class="ex">찾기표지 가 든 둘째 줄</span>"#,
                &when,
                r#"<span class="typ">메모</span>"#,
                None,
            ),
            // 끝난 일은 목록 아래 접힌 칸에 든다
            r#"<details id="done"><summary>완료 1</summary>"#,
            &li("done", "×", r#"<a href="/item/71">찾기표지 완료한 일</a>"#, &when, "", None),
        ],
    );
    let w = Web::start(board().set("/items?kind=all&q=zz&limit=51", json!([])));
    has(w.main("/search?q=zz"), "검색 결과가 없어요");
}

/// 검색은 50개에서 끊기지 않는다. 하나 더 물어 더 있으면 「더 보기」로 50개씩 더 열고(쿼리 `n`), API 가 한 번에 주는 200 뒤는
/// offset 으로 이어 받는다(2026-11-27, 075). 화면의 끝(1000)에서는 좁혀 보라는 말을 낸다.
#[test]
fn views_test_search_pages_by_fifty() {
    let rows = |from: i64, n: i64| -> Value {
        (from..from + n)
            .map(|i| json!({"id": 100 + i, "kind": "note", "title": format!("찾은 노트 {i}"), "excerpt": "", "tags": ["메모"], "status": "active", "day": "2026-10-27", "starts_at": null}))
            .collect()
    };
    let api = |limit: i64| format!("/items?kind=all&q=zz&limit={limit}");
    let next = |limit: i64, offset: i64| format!("/items?kind=all&q=zz&limit={limit}&offset={offset}");
    let mut routes =
        board().set(api(51), rows(0, 51)).set(api(101), rows(0, 70)).set(api(200), rows(0, 200)).set(next(51, 200), rows(200, 30));
    for offset in [200, 400, 600, 800] {
        routes = routes.set(next(200, offset), rows(offset, 200));
    }
    let w = Web::start(routes.set(next(1, 1000), rows(1000, 1)));
    let main = w.main("/search?q=zz");
    has(&main, r#"<a class="chip" href="/search?q=zz&amp;n=100">50개 더보기</a>"#);
    has(&main, "50개 이상");
    assert_eq!(main.matches(r#"href="/item/"#).count(), 50);
    // 다 편 뒤에는 링크가 없고 수가 그대로 나온다
    let all = w.main("/search?q=zz&n=100");
    hasnt(&all, "더보기</a>");
    has(&all, "70개");
    hasnt(&all, "이상");
    assert!(w.seen().contains(&api(101)));
    // 200 을 넘으면 offset 으로 이어 받아 한 목록으로 잇는다. 겹치는 줄이 없다
    let past = w.main("/search?q=zz&n=250");
    assert_eq!(past.matches(r#"href="/item/"#).count(), 230);
    has(&past, "230개");
    has(&past, r#"href="/item/329""#);
    hasnt(&past, "더보기</a>");
    assert!(w.seen().contains(&next(51, 200)));
    // 끝(1000)에서는 링크 대신 좁혀 보라는 말. 더 큰 값도 1000 으로 본다
    for n in ["1000", "5000"] {
        let capped = w.main(&format!("/search?q=zz&n={n}"));
        hasnt(&capped, "더보기</a>");
        has(&capped, "최대 1000개까지 표시 | 검색어를 더 넣어 주세요");
        assert_eq!(capped.matches(r#"href="/item/"#).count(), 1000);
    }
    // 뜻으로 찾은 줄을 이을 때(more=1)도 편 수가 이어진다
    has(w.main("/search?q=zz&more=1"), r#"href="/search?q=zz&amp;n=100""#);
}

/// 검색은 종류로 거른다(쿼리 `k`, 2026-11-27). 고른 종류만 API 에 묻고(only), 「더 보기」와 필터 링크가 검색어와 종류를 잇는다.
#[test]
fn views_test_search_filters_by_kind() {
    let rows: Value = (0..51)
        .map(|i| json!({"id": 100 + i, "kind": "task", "title": format!("찾은 일 {i}"), "excerpt": "", "tags": [], "status": "todo", "day": "2026-10-27", "starts_at": null}))
        .collect();
    let w = Web::start(board().set("/items?kind=all&q=zz&limit=51", json!([])).set("/items?kind=all&q=zz&limit=51&only=task", rows));
    let plain = w.main("/search?q=zz");
    in_order(
        &plain,
        &[
            r#"<div class="chips"><a class="chip on" href="/search?q=zz">전체</a>"#,
            r#"<a class="chip" href="/search?q=zz&amp;k=task">할 일</a>"#,
            r#"<a class="chip" href="/search?q=zz&amp;k=event">일정</a>"#,
            r#"<a class="chip" href="/search?q=zz&amp;k=note">노트</a></div>"#,
        ],
    );
    let tasks = w.main("/search?q=zz&k=task");
    has(&tasks, r#"<a class="chip on" href="/search?q=zz&amp;k=task">할 일</a>"#);
    has(&tasks, r#"<a class="chip" href="/search?q=zz">전체</a>"#);
    has(&tasks, r#"<a class="chip" href="/search?q=zz&amp;k=task&amp;n=100">50개 더보기</a>"#);
    assert_eq!(tasks.matches(r#"href="/item/"#).count(), 50);
    // 검색어가 없으면 필터도 없고, 모르는 종류는 없는 화면이다
    hasnt(w.main("/search"), r#"class="chips""#);
    assert_eq!(w.get("/search?q=zz&k=project").0, 404);
}

/// 검색은 목록 하나다. 글자로 찾은 것이 먼저 뜨고, `more=1` 은 뜻으로만 찾은 것을 같은 목록 끝에 같은 모양으로 붙인다.
#[test]
fn views_test_search_appends_meaning_hits() {
    let find = format!("/find?q={WORD}&limit=20");
    // 70 은 글자 찾기에도 있어 다시 붙지 않는다. 90 은 뜻으로만 찾았다. 같은 항목의 둘째 줄은 버린다
    let rows = json!({"partial": false, "rows": [
        {"item_id": 70, "document_id": 1, "title": "찾기표지 할 일", "excerpt": "x", "score": 0.9},
        {"item_id": 90, "document_id": 2, "title": "뜻으로 찾은 노트", "excerpt": "낱말은 없지만 뜻이 가까운 줄", "score": 0.8},
        {"item_id": 90, "document_id": 3, "title": "뜻으로 찾은 노트", "excerpt": "둘째 원문", "score": 0.7},
        {"item_id": 91, "document_id": 4, "title": "뜻으로 찾은 프로젝트", "excerpt": "y", "score": 0.6}]});
    // 글자 찾기는 할 일·일정·노트만 보인다. 프로젝트는 줄 모양이 없어 잇지 않는다
    let project = json!({"id": 91, "day": null, "kind": "project", "tags": [], "title": "뜻으로 찾은 프로젝트", "status": "active", "starts_at": null});
    let item = json!({"id": 90, "day": null, "kind": "note", "tags": [], "title": "뜻으로 찾은 노트", "status": "active", "starts_at": null, "body": "긴 본문"});
    let w = Web::start(board().set(&find, rows).set("/item?id=90", item).set("/item?id=91", project));
    let plain = w.main(&format!("/search?q={WORD}"));
    hasnt(&plain, "뜻으로 찾은 노트");
    assert!(!w.seen().iter().any(|p| p.starts_with("/find")), "처음 화면은 뜻으로 찾기를 기다리지 않는다");
    let more = w.main(&format!("/search?q={WORD}&more=1"));
    assert!(w.seen().contains(&find) && w.seen().contains(&"/item?id=90".to_owned()), "{:?}", w.seen());
    in_order(
        &more,
        &[
            r#"<a href="/item/73">찾기표지 노트</a>"#,
            r#"<a href="/item/90">뜻으로 찾은 노트</a><span class="ex">낱말은 없지만 뜻이 가까운 줄</span>"#,
        ],
    );
    assert_eq!(more.matches(r#"href="/item/70""#).count(), 1);
    assert_eq!(more.matches(r#"href="/item/90""#).count(), 1);
    hasnt(&more, "뜻으로 찾은 프로젝트");
    has(&more, "5개");
    // 뜻으로 찾기가 안 되면(모델이나 API 고장) 글자로 찾은 것만 보인다
    let down = Web::start(board());
    let main = down.main(&format!("/search?q={WORD}&more=1"));
    has(&main, r#"<a href="/item/73">찾기표지 노트</a>"#);
    has(&main, "4개");
    // 화면은 뜬 뒤 스스로 more=1 을 불러 목록을 잇는다. 이은 뒤에는 1분 새로 고침이 목록을 되돌리지 않는다
    let body = w.page(&format!("/search?q={WORD}"));
    has(&body, r#"u.searchParams.set("more","1")"#);
    has(&body, ".sheet.more");
    hasnt(w.page("/"), r#"u.searchParams.set("more","1")"#);
}

/// `re.search(r"<style>(.*)</style>", body, re.S)[1]`.
/// 페이지가 해시 주소로 싣는 CSS 를 그 자리에 넣은 뒤(`inlined`) 자른다.
fn style_of(body: &str) -> String {
    let body = inlined(body);
    let i = body.find("<style>").unwrap() + "<style>".len();
    body[i..body.rfind("</style>").unwrap()].to_owned()
}

#[test]
fn views_test_phone_css() {
    let w = Web::start(board());
    let body = w.body("/");
    let css = style_of(&body);
    let (wide, phone) = css.split_once("@media (max-width:767px){").unwrap();
    for rule in [
        ".tiles{grid-template-columns:repeat(auto-fit,minmax(6.75em,1fr))}",
        ".tile .sub:last-child{display:none}",
        ".grid,.daily,.week,.month{grid-template-columns:1fr}",
        PHONE_NAV,
    ] {
        has(phone, rule);
    }
    // 빈 날 줄은 넓은 화면에서도 숨긴다
    for rule in ["ul.dates li.blank{display:none}", ".card:has(#blank-days[open]) li.blank{display:grid}", "ul.dates .dln{display:block}"] {
        has(wide, rule);
    }
    has(wide, ".bar{position:sticky;top:0;");
    has(wide, ".grid.daily{display:grid;grid-template-columns:3fr 2fr}");
    has(phone, ".grid.daily{grid-template-columns:1fr}");
    has(wide, ".month{grid-template-columns:2fr 3fr}");
    has(wide, ".week{grid-template-columns:repeat(7,minmax(0,1fr))");
    has(wide, "@media (max-width:1199px){.week{grid-template-columns:1fr}.week .day h2 .tally{display:inline}");
    hasnt(wide, "repeat(4,");
    has(wide, ".card h2 .tally{display:none;");
    has(wide, ".week .day.empty>p.m{margin:0}}");
    has(wide, "body.board main{max-width:none}"); // 넓은 화면을 다 쓴다. 긴 글만 읽기 좋은 폭으로 둔다
    has(wide, ".md{max-width:680px;");
    hasnt(wide, "40rem");
    has(phone, "body.board main:has(.grid.daily){max-width:40rem}");
    has(phone, "body.board main:has(.sheet){max-width:40rem}");
    has(phone, PHONE_NAV);
    has(phone, "padding-top:calc(.6em + env(safe-area-inset-top, 0px))");
    has(phone, "body.board nav :is(a,.brand){min-height:var(--ctl);display:flex;align-items:center}");
    hasnt(phone, "nav>:not(.brand){display:none}");
    has(wide, ".grid.daily .chks{display:flex;flex-wrap:wrap;gap:.4em}");
    has(wide, ".grid.daily>.side{grid-column:2;grid-row:1}");
    has(phone, ".grid.daily>*{align-self:stretch}");
    hasnt(css, "overflow-x:hidden");
}

/// `[r.strip() for r in re.findall(r"[^{}]*\bnav\b[^{}]*\{display:none\}", css)]`. 중괄호 사이 조각에 낱말 nav 가 든 숨김 규칙.
fn nav_hides(css: &str) -> Vec<String> {
    let rule = "{display:none}";
    let word = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut out = Vec::new();
    for (i, _) in css.match_indices(rule) {
        let lo = css[..i].rfind(['{', '}']).map_or(0, |k| k + 1);
        let sel = &css[lo..i];
        let named = sel.match_indices("nav").any(|(k, _)| word(sel[..k].chars().next_back()) && word(sel[k + 3..].chars().next()));
        if named {
            out.push(sel.trim().to_owned() + rule);
        }
    }
    out
}

#[test]
fn views_test_phone_search_keeps_nav() {
    let w = Web::start(board());
    let body = w.body("/");
    let css = style_of(&body);
    let phone = css.split_once("@media (max-width:767px){").unwrap().1;
    // 폰에서 위 메뉴는 로고만 남고 링크는 아래 탭 막대가 든다(test_phone_tabs_carry_every_link)
    // 묶음 이름 줄도 넓은 화면의 옆 메뉴에만 있다(폰은 「더보기」 안에 든다)
    assert_eq!(
        nav_hides(phone),
        [".nfind,nav>.h{display:none}", "body.board nav>a:not(.brand){display:none}", "body.board nav>a.brand{display:none}"]
    );
    let day = main_of(&body);
    has(&day, r#"<div class="grid daily">"#);
    hasnt(&day, r#"class="tiles""#);
    for path in ["/search".to_owned(), format!("/search?q={WORD}")] {
        let body = w.body(&path);
        assert!(!body.contains(r#"class="tiles""#), "{path}");
        assert!(!body.contains(r#"class="grid"#), "{path}");
        // 검색은 화면 링크 어느 칸도 아니라 그쪽 불은 켜지 않는다(대시보드에 켜면 대시보드에 있는 것처럼 보인다)
        // 불은 좁은 메뉴 아래의 「검색」 링크에만 켠다
        let nav = body.split_once("<nav>").unwrap().1.split_once("</nav>").unwrap().0;
        let (links, foot) = nav.split_once(r#"<div class="nfoot">"#).unwrap();
        let (foot, tabs) = foot.split_once(r#"<div class="tabs""#).unwrap();
        assert!(links.contains(&format!(r#"<a href="/" class="">{}대시보드</a>"#, nav_icon("/"))), "{path}");
        for part in [links, tabs] {
            assert!(!part.contains(r#"aria-current="page""#) && !part.contains(r#"class="on""#), "{path}");
        }
        assert!(foot.contains(&format!(r#"<a href="/search" class="on" aria-current="page">{}검색</a>"#, icon("search"))), "{path}");
    }
}

#[test]
fn views_test_week_scroll_only_on_first_paint() {
    let w = Web::start(board());
    let scroll = r#"matchMedia("(max-width:1199px)").matches&&document.querySelector(".week .day.today")?.scrollIntoView();"#;
    for path in ["/".to_owned(), format!("/?view=week&at={AT}")] {
        let body = inlined(&w.body(&path));
        let script = between(&body, "<script>", "</script>").unwrap();
        let (first, tick) = script.split_once("setInterval(").unwrap();
        assert!(first.contains(scroll), "{path}");
        assert!(!tick.contains("scrollIntoView"), "{path}");
    }
    for path in ["/tasks", "/day/2026-10-26", "/status"] {
        assert!(!inlined(&w.body(path)).contains("scrollIntoView"), "{path}");
    }
}
