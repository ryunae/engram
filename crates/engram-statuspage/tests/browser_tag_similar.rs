//! 태그 화면의 「비슷한 이름」 묶음(2026-12-20). 묶음의 「합치기」는 바뀔 항목을 먼저 보여 주고, 「실행」을 눌러야 합친다.
//! 선택을 푼 태그는 빠지고, 고른 것 중 맨 앞(많이 쓴) 이름으로 합친다. 표기만 다른 묶음은 모두 골라져 있고, 품는 이름 묶음은 맨 앞만 골라져 있다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

#[test]
fn similar_group_previews_then_merges_only_the_ticked_names() {
    let rows: Vec<Value> = [("가게", 9), ("카페", 3), ("까페", 1), ("카 페", 1), ("북카페", 1)]
        .iter()
        .map(|(tag, n)| json!({"tag": tag, "n": n, "notes": n, "tasks": 0, "events": 0, "protected": false}))
        .collect();
    let html = Web::start(board().set("/tags", json!({"tags": rows, "aliases": [], "ops": []}))).body("/tags");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_tag_similar.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            Answer::json(200, &json!({"count": 2, "samples": ["글"], "applied": true}))
        }
        _ if r.navigation => Answer::html(&html, ""),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/tags");
    p.wait_shown("#similar .simlist form");
    let mut a = Asserts::default();
    a.eq(p.count("#similar .simlist form"), 2, "묶음은 둘(「가게」와 글자 하나 다른 「까페」는 다른 이름)");
    a.eq(
        p.eval("[...document.querySelectorAll('#similar [name=t]')].map(x => x.value + (x.checked ? '' : '-')).join()"),
        json!("카페,카 페,카페,북카페-"),
        "표기만 다른 묶음은 모두, 포함하는 이름 묶음은 맨 앞만 골라져 있다",
    );
    a.ok(!p.visible("#similar select") && !p.visible("#similar [name=target]"), "작업 고르기와 이름 칸은 보이지 않는다");

    p.click("#similar li:nth-child(2) input[value='북카페']");
    p.click("#similar li:nth-child(2) [data-tag-go=look]");
    p.wait_shown("#similar li:nth-child(2) [data-tag-go=yes]");
    a.eq(
        sent.borrow().clone(),
        vec![json!({"op": "tags", "tag_op": "merge", "names": ["카페", "북카페"], "target": "카페"})],
        "미리 보기만 간다",
    );
    let said = p.text("#similar li:nth-child(2) .said");
    a.ok(said.contains("북카페 -> 카페") && said.contains("항목 2개"), format!("바뀔 것을 먼저 말한다: {said}"));

    p.click("#similar li:nth-child(2) [data-tag-go=yes]");
    p.until("실행이 간다", |_| sent.borrow().len() == 2);
    a.eq(
        sent.borrow()[1].clone(),
        json!({"op": "tags", "tag_op": "merge", "names": ["카페", "북카페"], "target": "카페", "apply": true}),
        "실행을 눌러야 합친다",
    );
    a.check(&mut c, "/tags: 비슷한 이름 묶음은 미리 보기 뒤에 고른 태그만 합친다");
}
