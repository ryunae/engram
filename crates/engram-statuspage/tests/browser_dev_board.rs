//! 개발 보드(/dev?repo=)를 Chrome 으로 본다. 페이지와 `dev.json` 은 Rust 화면이 그린다(`dev_board_fixture`).
//! 서버는 흉내만 내고(가로채기), 화면이 어떤 요청을 보내는지 본다. `check(이름)` 하나가 확인 하나다.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::pages::{dev_board_fixture, kst_ago};
use engram_testkit::browser::{Answer, Asserts, Browser, Page, Req, View};
use engram_testkit::{Checks, Value, json};

#[derive(Default)]
struct S {
    data: Value,
    edits: usize,
    polls: usize,
}

type St = Rc<RefCell<S>>;

/// 60초 다시 받기를 `window.__ticks` 에 모아 시험이 부른다.
const TICKS: &str = "(() => {
    const real = window.setInterval;
    window.__ticks = [];
    window.setInterval = (fn, ms) => { if (ms === 60000) window.__ticks.push(fn); return real(fn, ms); };
  })()";
const TICK: &str = "Promise.all(window.__ticks.map(f => f()))";
const SKIP: &[&str] = &["Failed to load resource"];

/// `seed` 는 페이지보다 먼저 도는 스크립트(브라우저 저장소 채우기 등).
fn open<'b>(b: &'b mut Browser, fx: &'b Value, repo: &str, seed: &str, query: &str) -> (Page<'b>, St) {
    open_in(b, fx, repo, seed, query, View::new(1440, 900))
}

fn open_in<'b>(b: &'b mut Browser, fx: &'b Value, repo: &str, seed: &str, query: &str, view: View) -> (Page<'b>, St) {
    let s: St = Rc::new(RefCell::new(S { data: fx["data"][repo].clone(), ..S::default() }));
    let st = s.clone();
    let mut p = b.page(view, move |r: &Req| {
        let mut s = st.borrow_mut();
        match r.pathname() {
            "/dev" => {
                let want = r.param("repo").unwrap_or_default().replace("%2F", "/");
                let page = &fx["pages"][want.as_str()];
                if page.is_null() {
                    Answer::text(404, "")
                } else {
                    Answer::html(page["html"].as_str().unwrap(), page["policy"].as_str().unwrap())
                }
            }
            "/dev.json" => {
                s.polls += 1;
                Answer::json(200, &s.data)
            }
            "/edit" => {
                s.edits += 1;
                Answer::json(200, &json!({}))
            }
            _ => Answer::text(200, ""),
        }
    });
    p.init_script(TICKS);
    if !seed.is_empty() {
        p.init_script(seed);
    }
    p.goto(&format!("http://engram.test/dev?repo={}{query}", repo.replace('/', "%2F")));
    p.wait_shown("#dbbar");
    (p, s)
}

fn ids(p: &mut Page, sel: &str) -> Value {
    p.eval(&format!("[...document.querySelectorAll('{sel}')].map(n => +n.dataset.id)"))
}

#[test]
fn dev_board_test_real_browser() {
    let fx = dev_board_fixture();
    let mut b = common::browser();
    let mut c = Checks::new("browser_dev_board.rs");
    let b = &mut b;
    let fx = &fx;

    {
        let (mut p, _) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        a.ok(p.text("#dbbar [data-stage=done]").contains("끝남 3"), p.text("#dbbar"));
        a.ok(p.text("#dbbar [data-stage=todo]").contains("할 일 3"), p.text("#dbbar"));
        a.eq(p.count("#dbbar [data-stage]"), 5, "막대 칸 수");
        a.eq(p.errors(SKIP), vec![], "errors");
        a.check(&mut c, "막대 칸 수와 개수는 counts 그대로");
    }
    {
        let (mut p, _) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        a.eq(ids(&mut p, "#dbattn li"), json!([104, 102, 103]), "막힘, 만료, 검토 차례");
        a.ok(p.text("#dbattn li[data-id=\"104\"]").contains("키가 없다"), "막힌 이유");
        a.eq(p.attr("#dbattn li[data-id=\"103\"] a.pr", "href").as_deref(), Some("https://example.test/pull/3"), "PR 링크");
        a.ok(p.text("#dbnow").contains("진행 2 | 검토 1 | 막힘 1"), p.text("#dbnow"));
        // 봇 화면(work_page.rs)과 같은 클래스다: state + 상태 키
        for (id, key, word) in [(104, "blocked", "막힘"), (102, "expired", "만료"), (103, "review", "검토")] {
            a.eq(p.text(&format!("#dbattn li[data-id=\"{id}\"] .state.{key}")).as_str(), word, "상태 칩");
        }
        a.eq(p.eval(common::LOW_CONTRAST), json!([]), "대비");
        a.check(&mut c, "손봐야 할 것: 막힘, 만료, 검토");
        let mut a = Asserts::default();
        a.eq(ids(&mut p, "#dbready li"), json!([105, 106]), "바로 잡을 수 있는 것");
        a.ok(p.text("#dbready li[data-id=\"105\"]").contains("끝나면 #107 이 풀려요"), p.text("#dbready"));
        a.check(&mut c, "바로 잡을 수 있는 것: ready 둘, 후행 있는 쪽에 '끝나면 #N 이 풀려요'");
        let mut a = Asserts::default();
        a.eq(p.count("#db .late"), 0, "day 없는 자료에서 기한 지남");
        a.check(&mut c, "기한 지남은 day 가 지난 일에만(없는 자료)");
        let mut a = Asserts::default();
        let rows = p.eval("[...document.querySelectorAll('#dbact li')].map(n => n.textContent)");
        let rows = rows.as_array().unwrap();
        a.ok(rows[0].as_str().unwrap().contains("진행 중인 글"), &rows[0]);
        a.ok(rows.iter().any(|r| r.as_str().unwrap().contains("머지") && r.as_str().unwrap().contains("c1 커밋")), format!("{rows:?}"));
        a.check(&mut c, "최근 활동은 작업일지와 머지 PR 을 시간 차례로");
        let mut a = Asserts::default();
        a.eq(p.count("script:not([type]) + li, #db script"), 0, "script 요소");
        a.ok(p.text("#dbready").contains("<script>일</script>"), "제목 글자");
        a.ok(p.text("#dbact").contains("<script>막힘</script>"), "작업일지 글자");
        a.check(&mut c, "제목의 <script> 는 글자로");
        let mut a = Asserts::default();
        a.ok(p.text(".dbcheck").contains("다른 저장소에서 확인 대기 2"), "확인 대기 줄");
        a.eq(p.attr(".dbcheck a", "href").as_deref(), Some("/dev?repo=o%2Fc"), "링크");
        a.check(&mut c, "맨 위에 '다른 저장소에서 확인 대기 2'와 저장소 링크");
    }
    {
        let (mut p, _) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        p.click("#dbattn li[data-id=\"104\"]");
        p.wait_shown("#dbside");
        let side = p.text("#dbside");
        a.ok(side.contains("막힌 일") && side.contains("<script>막힘</script>") && side.contains("키가 없다"), &side);
        a.eq(p.attr("#dbside a.open", "href").as_deref(), Some("/item/104"), "항목 링크");
        a.check(&mut c, "줄을 누르면 오른쪽 칸에 마지막 작업일지와 항목 링크");
        let a = Asserts::default();
        let r = p.rect("#db");
        p.click_at(r.x + 10.0, r.y + 5.0);
        p.wait_for("document.querySelector('#dbside').hidden");
        a.check(&mut c, "빈 곳을 누르면 칸이 닫힌다");
    }
    {
        let (mut p, s) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        p.click("#dbready li[data-id=\"105\"]");
        p.wait_shown("#dbside");
        {
            let mut s = s.borrow_mut();
            let items = s.data["board"]["items"].as_array_mut().unwrap();
            let t = items.iter_mut().find(|t| t["id"] == 105).unwrap();
            t["status"] = json!("done");
            t["stage"] = json!("done");
            s.data["board"]["counts"]["done"] = json!(4);
            s.data["board"]["counts"]["todo"] = json!(2);
        }
        let before = s.borrow().polls;
        p.eval(TICK);
        a.eq(s.borrow().polls, before + 1, "다시 받음");
        a.ok(p.visible("#dbside") && p.text("#dbside").contains("앞 일"), "칸 유지");
        a.eq(ids(&mut p, "#dbready li"), json!([106]), "끝난 105 는 바로 잡을 것에서 빠진다");
        a.ok(p.text("#dbbar [data-stage=done]").contains("끝남 4"), p.text("#dbbar"));
        a.check(&mut c, "다시 받아도 오른쪽 칸이 남고 끝난 일은 끝남으로");
    }
    {
        let (mut p, s) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        {
            let mut s = s.borrow_mut();
            let items = s.data["board"]["items"].as_array_mut().unwrap();
            items.iter_mut().find(|t| t["id"] == 106).unwrap()["day"] = json!("2020-01-01");
        }
        p.eval(TICK);
        a.eq(ids(&mut p, "#dbattn li.late"), json!([106]), "기한 지난 106 이 손봐야 할 것에");
        a.ok(p.text("#dbnow").contains("기한 지남 1"), p.text("#dbnow"));
        a.check(&mut c, "기한 지남은 day 가 지난 일에만(있는 자료)");
    }
    {
        let (mut p, _) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        // 시험 브라우저의 press 는 / 를 모른다. 페이지에 키 눌림을 바로 보낸다
        p.eval("document.dispatchEvent(new KeyboardEvent('keydown', {key: '/', bubbles: true, cancelable: true}))");
        a.eq(p.eval("document.activeElement && document.activeElement.id"), json!("dbfind"), "/ 로 찾기 칸");
        p.type_text("#107");
        a.eq(ids(&mut p, "#db li[data-id]:not([hidden])"), json!([]), "107 은 지금, 바로에 없다");
        p.press("Escape");
        p.fill("#dbfind", "막힌");
        a.eq(ids(&mut p, "#dbattn li:not([hidden])"), json!([104]), "제목 일부로");
        a.check(&mut c, "찾기 칸에 #번호나 제목 일부를 치면 그 일만 남는다");
    }
    {
        // 마지막으로 본 때가 1시간 전이면 10분 전 글이 붙은 101 만 새 것이다
        let seed = format!("try{{localStorage.setItem('db-seen:o/a', String(Date.parse('{}')))}}catch(e){{}}", kst_ago(60));
        let (mut p, _) = open(b, fx, "o/a", &seed, "");
        let mut a = Asserts::default();
        a.eq(ids(&mut p, "#db li.new[data-id]"), json!([101]), "새 표시");
        p.click("#dbnewonly");
        a.eq(p.eval("[...document.querySelectorAll('#dbact li')].filter(n => !n.hidden).length"), json!(1), "새 것만");
        a.check(&mut c, "새로 생긴 것: 마지막 본 때 뒤에 바뀐 일에 표시, '새로 생긴 것만'을 누르면 그것만");
    }
    {
        let (mut p, _) = open(b, fx, "o/b", "", "");
        let mut a = Asserts::default();
        a.ok(p.text("#db").contains("아직 작업판 일이 없어요"), p.text("#db"));
        a.check(&mut c, "일이 없는 저장소는 '아직 작업판 일이 없어요'");
    }
    {
        // 저장소는 고르기 화면(/dev)에서 고른다. 보드 맨 위의 「‹ 저장소」가 그리로 간다
        let (mut p, _) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        a.eq(p.attr("a.dbback", "href").as_deref(), Some("/dev"), "돌아가기 링크");
        a.eq(p.count("#dbrepo"), 0, "드롭다운 없음");
        a.check(&mut c, "보드 맨 위 '< 저장소'로 고르기 화면에 간다");
    }
    {
        let (mut p, s) = open(b, fx, "o/a", "", "");
        p.click("#dbattn li[data-id=\"103\"]");
        p.wait_shown("#dbside");
        p.eval(TICK);
        p.idle(200);
        let n = s.borrow().edits;
        drop(p);
        c.check_d("/edit 를 한 번도 부르지 않는다", n == 0, n);
    }
    {
        let (mut p, _) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        p.press("2");
        p.wait_shown("#dbkanban");
        let cols = p.eval("[...document.querySelectorAll('#dbkanban [data-col]')].map(n => n.dataset.col)");
        a.eq(cols, json!(["todo", "doing", "review", "blocked", "done"]), "칸 차례");
        let heads = p.eval("[...document.querySelectorAll('#dbkanban [data-col] h3')].map(n => n.textContent)");
        a.eq(heads, json!(["할 일 3", "진행 2", "검토 1", "막힘 1", "끝남 3"]), "칸 수는 막대와 같다");
        a.eq(ids(&mut p, "#dbkanban [data-col=todo] li"), json!([105, 106, 107]), "할 일 칸");
        a.check(&mut c, "칸반 칸은 할 일, 진행, 검토, 막힘, 끝남, 수는 막대와 같다");
        let mut a = Asserts::default();
        a.ok(p.text("#dbkanban li[data-id=\"107\"]").contains("#105 기다림"), p.text("#dbkanban li[data-id=\"107\"]"));
        a.ok(p.text("#dbkanban li[data-id=\"101\"]").contains("codex"), p.text("#dbkanban li[data-id=\"101\"]"));
        a.ok(p.text("#dbkanban li[data-id=\"104\"]").contains("키가 없다"), p.text("#dbkanban li[data-id=\"104\"]"));
        a.check(&mut c, "카드 오른쪽 위는 담당, 없으면 '#N 기다림'이나 막힌 이유");
        let mut a = Asserts::default();
        p.press("1");
        p.wait_shown("#dbnow");
        a.eq(p.count("#dbkanban"), 0, "칸반이 사라짐");
        a.check(&mut c, "2 를 누르면 칸반, 1 을 누르면 문서");
    }
    {
        // 막힌 일 104 에 작업 칸 kind 를 준다. 없거나 모르는 값은 그냥 막힘이다
        let (mut p, s) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        let set_kind = |kind: &str| {
            let mut s = s.borrow_mut();
            for t in s.data["board"]["items"].as_array_mut().unwrap() {
                if t["id"] == 104 {
                    t["props"]["kind"] = json!(kind);
                }
            }
        };
        a.eq(p.text("#dbattn li[data-id=\"104\"] .state.blocked").as_str(), "막힘", "kind 없음");
        set_kind("decision");
        p.eval(TICK);
        a.eq(p.text("#dbattn li[data-id=\"104\"] .state.decision").as_str(), "결정 대기", "딱지");
        a.ok(p.text("#dbnow").contains("막힘 1"), "수는 막힘 칸 그대로");
        p.click("#dbattn li[data-id=\"104\"]");
        p.wait_shown("#dbside");
        a.ok(p.text("#dbside .m").contains("결정 대기") && p.text("#dbside .why").contains("정할 것: 키가 없다"), p.text("#dbside"));
        set_kind("hold");
        p.eval(TICK);
        a.eq(p.text("#dbattn li[data-id=\"104\"] .state.hold").as_str(), "보류", "딱지");
        a.ok(p.text("#dbside .why.hold").contains("미룬 이유: 키가 없다"), p.text("#dbside"));
        p.press("2");
        p.wait_shown("#dbkanban");
        a.ok(
            p.text("#dbkanban [data-col=blocked] li[data-id=\"104\"] .key").contains("#104 | 보류"),
            p.text("#dbkanban [data-col=blocked]"),
        );
        set_kind("later");
        p.eval(TICK);
        p.press("1");
        p.wait_shown("#dbnow");
        a.eq(p.text("#dbattn li[data-id=\"104\"] .state.blocked").as_str(), "막힘", "모르는 값");
        a.eq(p.errors(SKIP), vec![], "errors");
        a.check(&mut c, "막힌 일은 kind 로 '보류''결정 대기'를 가른다");
    }
    {
        let (mut p, s) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        {
            let mut s = s.borrow_mut();
            let items = s.data["board"]["items"].as_array_mut().unwrap();
            for id in 111..123 {
                items.push(json!({"id": id, "title": format!("끝낸 일 {id}"), "status": "done", "stage": "done", "deps": [], "waiting": [], "props": {}, "assignee": null}));
            }
            s.data["board"]["counts"]["done"] = json!(15);
        }
        p.eval(TICK);
        p.press("2");
        p.wait_shown("#dbkanban");
        a.eq(p.count("#dbkanban [data-col=done] li"), 12, "끝남 카드 수");
        a.ok(p.text("#dbkanban [data-col=done]").contains("외 3"), p.text("#dbkanban [data-col=done]"));
        a.check(&mut c, "끝남은 최근 12개, 나머지는 '외 N'");
    }
    {
        // A(201, 끝남) → B(202) → C(203), D(204) → E(205), 홀로 F(206), 다른 프로젝트의 X(207) → G(208)
        let (mut p, s) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        {
            let t = |id: i64, stage: &str, deps: Vec<i64>| {
                let status = if stage == "done" { "done" } else { "todo" };
                json!({"id": id, "title": format!("일 {id}"), "status": status, "stage": stage, "deps": deps, "waiting": [], "props": {}, "assignee": null})
            };
            let mut s = s.borrow_mut();
            s.data["board"]["items"] = json!([
                t(201, "done", vec![]),
                t(202, "doing", vec![201]),
                t(203, "waiting", vec![202]),
                t(204, "ready", vec![]),
                t(205, "waiting", vec![204]),
                t(206, "ready", vec![]),
                t(208, "waiting", vec![207])
            ]);
            s.data["board"]["outside"] = json!([{"id": 207, "title": "다른 프로젝트의 X", "status": "todo"}]);
        }
        p.eval(TICK);
        p.press("3");
        p.wait_shown("#dbgraph");
        let step = |p: &mut Page, n: i64| ids(p, &format!("#dbgraph [data-step=\"{n}\"] li"));
        a.eq(step(&mut p, 1), json!([201, 204, 207]), "1단계");
        a.eq(step(&mut p, 2), json!([202, 205, 208]), "2단계");
        a.eq(step(&mut p, 3), json!([203]), "3단계");
        a.ok(p.text("#dbgraph [data-step=\"1\"] h3").contains("1/2 끝남"), p.text("#dbgraph [data-step=\"1\"] h3"));
        a.eq(p.count("#dbgraph li.ghost[data-id=\"207\"]"), 1, "판 밖 선행은 흐린 카드");
        a.check(&mut c, "단계: 선행 없는 일이 1단계, 칸 머리에 'n/m 끝남'");
        let mut a = Asserts::default();
        a.ok(p.text("#dbchain").contains("남은 최장 사슬 2단계: #202 -> #203"), p.text("#dbchain"));
        a.check(&mut c, "최장 사슬 문장 '남은 최장 사슬 k단계: #a -> #b'");
        let mut a = Asserts::default();
        a.ok(p.text("#dbgraph .loose").contains("선후 없는 일 1"), p.text("#dbgraph .loose"));
        a.eq(p.count("#dbgraph [data-step] li[data-id=\"206\"]"), 0, "F 는 단계에 없다");
        a.check(&mut c, "선후 없는 F 는 접힌 '선후 없는 일 1'");
        let mut a = Asserts::default();
        a.eq(p.count("#dbgraph svg path.a"), 4, "선 수");
        a.check(&mut c, "선은 선후 수만큼");
        let mut a = Asserts::default();
        p.hover("#dbgraph li[data-id=\"202\"]");
        a.eq(ids(&mut p, "#dbgraph [data-step] li.dim"), json!([204, 207, 205, 208]), "흐린 카드");
        a.check(&mut c, "카드에 올리면 앞뒤만 남고 나머지는 흐리게");
    }
    {
        let (mut p, _) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        let head = p.text("#dbhead");
        a.ok(head.contains("일 10개 | 끝남 3") && head.contains("마지막 변경 10분 전"), &head);
        a.check(&mut c, "머리 줄: 일 N개 | 끝남 M | 마지막 변경");
    }
    {
        // 작업일지 없이 바뀐 일(105, 5분 전)도 새 것이다
        let seed = format!("try{{localStorage.setItem('db-seen:o/a', String(Date.parse('{}')))}}catch(e){{}}", kst_ago(60));
        let (mut p, s) = open(b, fx, "o/a", &seed, "");
        let mut a = Asserts::default();
        s.borrow_mut().data["board"]["changed"] = json!({"105": kst_ago(5), "106": kst_ago(600)});
        p.eval(TICK);
        a.eq(ids(&mut p, "#dbnow li.new[data-id]"), json!([105]), "바뀐 시각으로 새 표시");
        a.check(&mut c, "새로 생긴 것: 작업일지가 없어도 마지막으로 바뀐 때가 뒤면 표시");
    }
    {
        let (mut p, s) = open(b, fx, "o/a", "", "");
        let mut a = Asserts::default();
        {
            let mut s = s.borrow_mut();
            let items = s.data["board"]["items"].as_array_mut().unwrap();
            items.push(json!({"id": 401, "title": "앞 401", "status": "todo", "stage": "ready", "deps": [], "waiting": [], "props": {}, "assignee": null}));
            items.push(json!({"id": 402, "title": "뒤 402", "status": "todo", "stage": "waiting", "deps": [401], "waiting": [401], "props": {}, "assignee": null}));
        }
        p.eval(TICK);
        p.press("3");
        p.wait_shown("#dbgraph");
        p.click("#dbgraph .loose summary");
        a.ok(p.eval("document.querySelector('#dbgraph .loose').open") == json!(true), "펼침");
        p.eval(TICK);
        a.ok(p.eval("document.querySelector('#dbgraph .loose').open") == json!(true), "다시 받은 뒤에도 펼침");
        p.press("1");
        p.wait_shown("#dbnow");
        p.focus("#dbready li[data-id=\"105\"]");
        p.eval(TICK);
        a.eq(p.eval("document.activeElement && document.activeElement.dataset.id"), json!("105"), "포커스 유지");
        a.check(&mut c, "다시 받아도 펼친 상자와 포커스한 줄이 그대로");
    }
    {
        // 휴대폰 폭: 보기 단추(문서·칸반·선후 그래프)가 아래쪽 메뉴 뒤로 숨지 않고 보드 위에 있다
        let (mut p, _) = open_in(b, fx, "o/a", "", "", View::new(390, 844).phone());
        let mut a = Asserts::default();
        let r = p.rect(r#".dbtools [data-view="kanban"]"#);
        let find = p.rect("#dbfind");
        a.ok(r.h > 0.0 && r.y < find.y + find.h + 80.0, format!("보기 단추가 찾기 칸 곁에 있다 {r:?} {find:?}"));
        let kbd = p.eval("[...document.querySelectorAll('.dbtools kbd')].filter(k => k.getBoundingClientRect().width > 0).length");
        a.eq(kbd, json!(0), "휴대폰에는 키 안내(1·2·3)가 없다");
        // 담당 칩: 이름과 수 사이가 붙지 않는다(전역 .chip 의 flex 가 띄어쓰기를 먹지 않게)
        let gap = p.eval("(() => { const c = document.querySelector('#dbnow .chips > *'); const b = c.querySelector('b'), t = b.nextSibling, r = document.createRange(); r.setStart(t, 1); r.setEnd(t, t.textContent.length); return [...r.getClientRects()].map(x => x.width > 0 ? Math.round(x.left - b.getBoundingClientRect().right) : null).find(v => v != null); })()");
        a.ok(gap.as_f64().is_some_and(|g| g >= 2.0), format!("칩 이름과 수 사이 {gap}"));
        p.tap(r#".dbtools [data-view="kanban"]"#);
        p.wait_shown("#dbkanban");
        a.check(&mut c, "휴대폰에서도 보기 단추로 칸반을 연다");
    }
    {
        // #4086: 오늘 본 뒤에 머지된 PR 은 새 것, 300개 밖 일의 작업일지에도 제목, 할 일·진행 칸에도 「외 N」
        let seed = format!("try{{localStorage.setItem('db-seen:o/a', String(Date.parse('{}')))}}catch(e){{}}", kst_ago(60));
        let (mut p, s) = open(b, fx, "o/a", &seed, "");
        let mut a = Asserts::default();
        {
            let mut st = s.borrow_mut();
            let now = engram_testkit::time::Dt::now_kst();
            let (y, m, d) = now.ymd();
            st.data["merged"]
                .as_array_mut()
                .unwrap()
                .push(json!({"title": "방금 머지한 PR", "day": format!("{y:04}-{m:02}-{d:02}"), "t": now.0 - 600}));
            st.data["board"]["logs"]
                .as_array_mut()
                .unwrap()
                .push(json!({"task": 999, "at": kst_ago(2000), "text": "오래된 글", "by": "mybot", "title": "보드 밖의 일"}));
            st.data["board"]["counts"]["todo"] = json!(300);
        }
        p.eval(TICK);
        p.idle(200);
        let merged_new = p.eval("[...document.querySelectorAll('#dbact li.merge.new')].map(n => n.textContent).join('|')");
        a.ok(merged_new.as_str().unwrap_or("").contains("방금 머지한 PR"), &merged_new);
        a.ok(p.text("#dbact").contains("보드 밖의 일"), "300개 밖 일의 제목");
        p.press("2");
        p.wait_shown("#dbkanban");
        let more = p.text(r#"[data-col="todo"] p.m"#);
        a.ok(more.contains("외 297"), &more);
        a.check(&mut c, "오늘 본 뒤 머지는 새 것, 보드 밖 일 글에도 제목, 할 일 칸에도 외 N");
    }
}
