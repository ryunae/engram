//! 작업판 화면(/canvas/<id> 의 흐름 보기, /bots, 프로젝트 줄). 가짜 API 를 쓴다.
//! 화면 함수(`pages.fold_line`, `pages.project_task`)는 `--calls` 로 부른다.
//!
//! Chrome 으로 보는 시험은 `browser_flow_page.rs` 에 있다.
//! 그 시험에 넘기던 HTML, CSP, canvas.json 은 `common::pages::work_fixture` 가 만든다.

mod common;

use common::Calls;
use common::pages::*;
use common::with;
use engram_testkit::{Value, json};

fn has_work(body: &str) -> bool {
    boot(body).get("work").is_some()
}

fn json_of(site: &Site, path: &str) -> (u16, Value) {
    let r = site.fetch(path);
    (r.status, r.json())
}

/// `body[body.index(needle) - before : body.index(needle) + after]`. 글자 단위다.
fn around(body: &str, needle: &str, before: usize, after: usize) -> String {
    let at = body[..body.find(needle).unwrap()].chars().count();
    body.chars().skip(at - before).take(before + after).collect()
}

// ---- WorkDown ----

#[test]
fn test_step_view_falls_back_to_the_board() {
    let site = Site::start(canvas_routes());
    let (code, body) = site.get("/canvas/10?view=steps");
    assert_eq!((code, has_work(&body)), (200, false));
    assert_not_in(&body, "setInterval");
}

#[test]
fn test_json_says_the_same() {
    let site = Site::start(canvas_routes());
    let (code, d) = json_of(&site, "/canvas.json?id=10&view=steps");
    assert_eq!((code, d.get("work").is_some()), (200, false));
}

// ---- RepoSteps ----

fn repo_site() -> Site {
    Site::start(put(work_routes(), "/work?repo=o%2Fn", chain()))
}

#[test]
fn test_bad_repo_falls_back_to_the_board() {
    let (code, body) = repo_site().get("/canvas/12?view=steps&repo=%3Cb%3E");
    assert_eq!((code, has_work(&body)), (200, false));
    assert_not_in(boot(&body).get("repo").and_then(Value::as_str).unwrap_or(""), "<b>");
    // 판 보기로 바로 열어도 모양이 틀린 저장소는 싣지 않는다
    let (_, d) = json_of(&repo_site(), "/canvas.json?id=12&view=board&repo=%3Cb%3E");
    assert!(d.get("repo").is_none());
}

// ---- FlowDefault ----

#[test]
fn test_board_view_has_no_work() {
    let site = Site::start(work_routes());
    let (code, d) = json_of(&site, "/canvas.json?id=10&view=board");
    assert_eq!((code, d.get("work").is_some()), (200, false));
}

// ---- BoardLook ----

#[test]
fn test_step_styles_do_not_change_board_cards() {
    let css = Calls::new().ok("pages.const", json!(["CANVAS_CSS"]));
    assert_eq!(css.as_str().unwrap().matches(".card.done{opacity").count(), 0);
}

// ---- Situation ----

fn situation(now: Value) -> Site {
    let more = routes([
        ("/work/now", now),
        ("/activity?days=7&per_actor=30", json!([])),
        ("/activity?days=7&per_actor=200&actor=mybot", json!([])),
    ]);
    Site::start(merge(work_routes(), more))
}

#[test]
fn test_bots_top_shows_both_groups() {
    let (code, body) = situation(work_now()).get("/bots");
    assert_eq!(code, 200);
    assert_in_order(&body, &["지금 하는 일", "돌고 있는 일", "확인 필요", "막힌 일", "검토 일", "만료 일", "증거 없는 일"]);
}

/// 확인 필요의 이유는 상태 칩이다. 클래스는 `state` + 상태 키로 개발 보드(browser_dev_board.rs)와 같다.
#[test]
fn test_check_reasons_are_state_chips() {
    let (_, body) = situation(work_now()).get("/bots");
    assert_in(&body, r#"<span class="state blocked">막힘</span>"#);
    assert_in(&body, r#"<span class="state review">검토</span>"#);
    assert_in(&body, r#"<span class="state expired">만료</span>"#);
    assert_in(&body, r#"<span class="state">증거 없음</span>"#);
}

/// `assertRegex(line, "1시간 3[0-9]분 남음")`.
fn left_95_minutes(line: &str) -> bool {
    line.match_indices("1시간 3").any(|(i, m)| {
        let rest = &line[i + m.len()..];
        rest.starts_with(|c: char| c.is_ascii_digit()) && rest[1..].starts_with("분 남음")
    })
}

#[test]
fn test_a_live_line_has_who_what_where_and_time() {
    let body = situation(work_now()).get("/bots").1;
    let line = around(&body, "돌고 있는 일", 80, 160);
    assert_in(&line, "codex");
    assert_in(&line, "큰 일");
    assert!(left_95_minutes(&line), "{line}");
}

#[test]
fn test_check_lines_say_why() {
    let body = situation(work_now()).get("/bots").1;
    for word in ["막힘", "키가 없다", "검토", "https://example.test/pull/9", "만료", "증거 없음"] {
        assert_in(&body, word);
    }
}

/// 막힌 일은 작업 칸 kind 로 갈린다. 강조색은 결정 대기뿐이고 보류는 회색, 그냥 막힘은 주의색이다(page.css `.state`). 모르는 값은 막힘으로 본다.
#[test]
fn test_blocked_lines_say_hold_or_decision() {
    let check = json!({"now": [], "check": [
        row(3, "미룬 일", "blocked", json!({"props": {"blocked_on": "다음 달에", "kind": "hold"}})),
        row(4, "정할 일", "blocked", json!({"props": {"blocked_on": "규칙 둘", "kind": "decision"}})),
        row(5, "막힌 일", "blocked", json!({"props": {"blocked_on": "키 없음", "kind": "later"}}))]});
    let site = Site::start(merge(work_routes(), routes([("/work/now", check), ("/activity?days=7&per_actor=30", json!([]))])));
    let body = site.get("/bots").1;
    // 줄은 상태 칩, 제목과 프로젝트 칩, 그 아래 흐린 사유 순서다
    assert_in(
        &body,
        r#"<li class="wrow"><span class="state hold">보류</span><span class="wt"><a href="/item/3">미룬 일</a>&ensp;<span class="pj">시험 스튜디오</span></span><span class="wwhy" title="다음 달에">다음 달에</span></li>"#,
    );
    assert_in(
        &body,
        r#"<li class="wrow"><span class="state decision">결정 대기</span><span class="wt"><a href="/item/4">정할 일</a>&ensp;<span class="pj">시험 스튜디오</span></span><span class="wwhy" title="규칙 둘">규칙 둘</span></li>"#,
    );
    assert_in(
        &body,
        r#"<li class="wrow"><span class="state blocked">막힘</span><span class="wt"><a href="/item/5">막힌 일</a>&ensp;<span class="pj">시험 스튜디오</span></span><span class="wwhy" title="키 없음">키 없음</span></li>"#,
    );
    // 사용자가 정할 것(결정 대기)이 맨 위다. 나머지 수는 스위치가 말하고, 모든 폭에서 CSS 가 그 스위치 뒤로 접는다(12/18)
    let at = |word: &str| body.find(word).unwrap_or_else(|| panic!("{word}"));
    assert!(at("정할 일") < at("미룬 일") && at("미룬 일") < at("막힌 일"), "결정 대기 먼저, 나머지는 받은 순서");
    assert_in(&body, r#"</li></ul><details id="m-check" class="moresw"><summary>2개 더보기</summary></details>"#);
    // 결정 대기뿐이면 스위치가 없다
    let only = json!({"now": [], "check": [row(4, "정할 일", "blocked", json!({"props": {"blocked_on": "규칙 둘", "kind": "decision"}}))]});
    let site = Site::start(merge(work_routes(), routes([("/work/now", only), ("/activity?days=7&per_actor=30", json!([]))])));
    assert_not_in(&site.get("/bots").1, "moresw");
}

/// 맨 위 두 묶음의 줄은 개발 보드 줄 모양이다: 예외 상태 칩(진행 줄에는 없다), 제목 링크, 제목 뒤 프로젝트 칩, 오른쪽 흐린 글(봇, 남은 시간), 아래 사유 한 줄(잘리므로 title 에 전체).
/// 칸을 세로줄( | )로 이어 붙이지 않는다.
#[test]
fn test_top_rows_are_cells_not_piped_text() {
    let body = situation(work_now()).get("/bots").1;
    let (from, to) = (body.find(r#"<div class="workcards">"#).unwrap(), body.find("만료 일").unwrap());
    let cards = &body[from..body[to..].find("</section>").unwrap() + to];
    assert_not_in(cards, " | ");
    assert_eq!(cards.matches(r#"<li class="wrow">"#).count(), 5);
    assert_in(
        cards,
        r#"<li class="wrow"><span class="wt"><a href="/item/31">돌고 있는 일</a>&ensp;<span class="pj">큰 일</span></span><span class="wmeta"><span>codex</span><span>1시간 3"#,
    );
    assert_in(
        cards,
        r#"<li class="wrow"><span class="state blocked">막힘</span><span class="wt"><a href="/item/32">막힌 일</a>&ensp;<span class="pj">시험 스튜디오</span></span><span class="wmeta"><span>mybot</span></span><span class="wwhy" title="키가 없다">키가 없다</span></li>"#,
    );
    assert_in(
        cards,
        r#"<li class="wrow"><span class="state review">검토</span><span class="wt"><a href="/item/33">검토 일</a>&ensp;<span class="pj">시험 스튜디오</span></span><span class="wmeta"><span>mybot</span></span><span class="wwhy"><a href="https://example.test/pull/9" rel="noopener">https://example.test/pull/9</a></span></li>"#,
    );
    // 잠금 풀기 단추는 오른쪽 글 뒤, 줄 안에 있다
    assert_in(
        cards,
        r#"<span class="wt"><a href="/item/34">만료 일</a>&ensp;<span class="pj">시험 스튜디오</span></span><span class="wmeta"><span>codex</span></span><button type="button" class="unlock" data-id="34">잠금 풀기</button></li>"#,
    );
}

#[test]
fn test_one_bot_page_does_not_read_work() {
    let site = situation(work_now());
    site.clear_seen();
    let body = site.get("/bots/mybot").1;
    assert_not_in(&body, "지금 하는 일");
    assert!(!site.seen().iter().any(|p| p == "/work/now"));
}

#[test]
fn test_unlock_is_only_on_expired_lines() {
    let body = situation(work_now()).get("/bots").1;
    assert_eq!(body.matches(r#"class="unlock""#).count(), 1);
    assert_in(&around(&body, r#"class="unlock""#, 10, 60), r#"data-id="34""#);
}

#[test]
fn test_escapes_what_bots_wrote() {
    let soon = soon();
    let evil = json!({"now": [row(1, "<script>x</script>", "doing", json!({"assignee": "a<b", "live": true, "until": soon, "project": "p<q"}))],
                      "check": [row(2, "t", "review", json!({"assignee": "m", "props": {"pr": "javascript:alert(1)"}})),
                                row(3, "<b>", "blocked", json!({"props": {"blocked_on": "<i>"}}))]});
    // /work/now 를 바꿔 끼워 띄운다
    let site = Site::start(merge(work_routes(), routes([("/work/now", evil), ("/activity?days=7&per_actor=30", json!([]))])));
    let body = site.get("/bots").1;
    for raw in ["<script>x</script>", "a<b", "p<q", "<i>"] {
        assert_not_in(&body, raw);
    }
    assert_not_in(&body, r#"href="javascript:"#);
}

// ---- WithoutWork ----

#[test]
fn test_bots_page_shows_an_alias_and_encodes_the_link() {
    let alias = "grokbot(개발봇)";
    let encoded = "grokbot%28%EA%B0%9C%EB%B0%9C%EB%B4%87%29";
    let group = json!({"actor": alias, "total": 3, "today": 1, "last_at": "2026-10-29T08:33:00+09:00", "rows": []});
    let one = format!("/activity?days=7&per_actor=200&actor={encoded}");
    let wrote = json!({"type": "document", "received_at": "2026-10-29T08:33:00+09:00", "actor": alias, "document_id": 1, "said_by": "bot", "text": "글"});
    let today = json!([{"actor": alias, "total": 1, "asked": 0, "last_at": "2026-10-29T08:33:00+09:00", "rows": [wrote]}]);
    let site = Site::start(put(put(canvas_routes(), bots_api(&now_day()), today), one, json!([group])));
    let (code, body) = site.get("/bots");
    assert_eq!(code, 200);
    assert_in(&body, alias);
    assert_in(&body, &format!("/bots/{encoded}"));
    site.clear_seen();
    let (code, one) = site.get(&format!("/bots/{encoded}"));
    assert_eq!(code, 200);
    assert_in(&one, alias);
    assert!(site.seen().iter().any(|p| p.contains(&format!("actor={encoded}"))), "{:?}", site.seen());
}

#[test]
fn test_bots_still_work_when_the_board_is_not_there() {
    let site = Site::start(put(canvas_routes(), bots_api(&now_day()), no_bot_rows()));
    let (code, body) = site.get("/bots");
    assert_eq!(code, 200);
    assert_not_in(&body, "지금 하는 일");
}

// ---- Chip ----

/// `pages.fold_line(D, "오늘", [], 0, work_check=n)`. 이름 인자 대신 자리 인자로 준다(bots, review 는 기본값).
fn fold_line(work_check: Option<i64>) -> String {
    let d = json!({"period": {"notes_total": 0}, "triage": 0, "activity": []});
    let args = match work_check {
        Some(n) => json!([d, "오늘", [], 0, null, null, n]),
        None => json!([d, "오늘", [], 0]),
    };
    Calls::new().ok("pages.fold_line", args).as_str().unwrap().to_owned()
}

#[test]
fn test_shows_a_count() {
    assert_in(&fold_line(Some(4)), ">결정 대기 4<");
}

#[test]
fn test_hides_at_zero() {
    assert_not_in(&fold_line(None), "결정 대기");
}

// ---- ProjectRows ----

fn project_task(c: &mut Calls, task: &Value, work: Option<&Value>) -> String {
    let args = match work {
        Some(w) => json!([task, "todo", null, w]),
        None => json!([task, "todo"]),
    };
    c.ok("pages.project_task", args).as_str().unwrap().to_owned()
}

fn row_task() -> Value {
    json!({"id": 21, "title": "남은 할 일", "day": null, "project": null})
}

/// `PROJECT_TASKS["items"]`.
fn project_tasks() -> [Value; 2] {
    [
        row(21, "남은 할 일", "doing", json!({"assignee": "codex", "live": true, "until": soon()})),
        row(25, "두 번째 일", "expired", json!({"assignee": "mybot"})),
    ]
}

#[test]
fn test_row_has_stage_and_owner() {
    let mut c = Calls::new();
    // 진행은 정상 상태라 칩 없이 맡은 봇 이름만 적는다(UI 규칙 6)
    let got = project_task(&mut c, &row_task(), Some(&project_tasks()[0]));
    assert_in(&got, r#"<span class="badge">codex</span>"#);
    assert_not_in(&got, r#"class="state"#);
    // 대기(앞일을 기다림)는 흐린 글자다
    let waiting = project_task(&mut c, &row_task(), Some(&row(21, "남은 할 일", "waiting", json!({}))));
    assert_in(&waiting, r#"<span class="badge">대기</span>"#);
    assert_not_in(&waiting, r#"class="state"#);
    // 손이 가야 하는 단계는 줄 끝 칸 맨 앞의 칩이고, 봇 화면과 개발 보드와 같은 클래스다
    let review = project_task(&mut c, &row_task(), Some(&row(21, "남은 할 일", "review", json!({"assignee": "mybot"}))));
    assert_in(&review, r#"<span class="badge"><span class="state review">검토</span> mybot</span>"#);
}

/// 막힌 줄의 칩은 작업 칸 kind 를 따른다. 작업 칸이 없으면 막힘이다.
#[test]
fn test_a_blocked_row_says_decision_hold_or_blocked() {
    let mut c = Calls::new();
    let stuck = |kind: &str| with(&project_tasks()[0], json!({"stage": "blocked", "props": {"kind": kind}}));
    for (work, chip) in [
        (stuck("decision"), r#"<span class="state decision">결정 대기</span> "#),
        (stuck("hold"), r#"<span class="state hold">보류</span> "#),
        (stuck("later"), r#"<span class="state blocked">막힘</span> "#),
        (json!(null), r#"<span class="state blocked">막힘</span> "#),
    ] {
        let got = c.ok("pages.project_task", json!([row_task(), "blocked", null, work])).as_str().unwrap().to_owned();
        // 날짜가 없으면 「날짜 없음」을 적지 않고 칩만 남는다
        assert_in(&got, &format!(r#"<span class="badge">{}"#, chip.trim_end()));
        assert_not_in(&got, "날짜 없음");
    }
}

#[test]
fn test_a_row_without_work_is_the_same_as_before() {
    let mut c = Calls::new();
    let none = c.ok("pages.project_task", json!([row_task(), "todo", null, null])).as_str().unwrap().to_owned();
    assert_eq!(none, project_task(&mut c, &row_task(), None));
}

#[test]
fn test_only_an_expired_row_unlocks() {
    let mut c = Calls::new();
    let [doing, expired] = project_tasks();
    assert_not_in(&project_task(&mut c, &row_task(), Some(&doing)), "unlock");
    let got = project_task(&mut c, &with(&row_task(), json!({"id": 25})), Some(&expired));
    // 버튼은 줄 끝 칸(badge) 안에 있다. 형제로 나가면 3칸 격자의 다음 줄 좁은 기호 칸으로 밀려 세로로 깨진다
    assert_in(&got, r#"<button type="button" class="unlock" data-id="25">잠금 풀기</button></span></li>"#);
}

// ---- StepPage ----

/// 쓰기 거절 줄은 개발 화면이 아니라 「봇이 한 일」(오늘)에 있고, 제목과 한 일 아래 맨 끝에 놓인다.
/// 이유는 아는 코드면 쉬운 말로, 모르는 코드면 코드를 내지 않고 「기타 거절」로 적는다. 이름표는 괄호 안에.
#[test]
fn test_bots_page_shows_rejects() {
    let rejects = json!({"days": 7, "total": 5, "recent": [],
        "by": [{"reason": "version_conflict", "actor": "mybot", "n": 3}, {"reason": "actor_mismatch", "actor": null, "n": 1},
               {"reason": "made_up_code", "actor": "<b>x</b>", "n": 1}, {"reason": "bad_request", "actor": null, "n": 0}]});
    let site = Site::start(put(put(work_routes(), "/work/now", json!({"now": [], "check": []})), "/rejects", rejects));
    let (code, body) = site.get("/bots");
    assert_eq!(code, 200);
    assert_in(
        &body,
        "지난 7일 쓰기 거절 5건 | 그사이 변경됨(mybot) 3건, 이름표가 토큰과 다름(이름표 없음) 1건, 기타 거절(&lt;b&gt;x&lt;/b&gt;) 1건",
    );
    assert_not_in(&body, "made_up_code");
    assert_in_order(&body, &["<h1>", "지금 하는 일", "devrejects"]);
    let none = Site::start(put(work_routes(), "/rejects", json!({"days": 7, "total": 0, "by": [], "recent": []})));
    assert_not_in(&none.get("/bots").1, "devrejects");
}
