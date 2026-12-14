//! 폰에서 작은 체크 상자의 눌리는 자리(2026-12-15, 폰 모양 점검). 상자 그림은 13px 그대로고 눌리는 자리만 44px 다.
//! 본문 할 일 줄과 틀 항목 표의 칸은 높이도 44px 이상이라 이웃한 자리가 겹치지 않는다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

/// 고른 상자마다 가운데에서 위아래·좌우 21px 떨어진 곳을 눌러도 그 상자가 받는가.
fn hit(sel: &str) -> String {
    format!(
        "(() => {{ const xs = [...document.querySelectorAll(\"{sel}\")]; return xs.length > 0 && xs.every(x => {{ x.scrollIntoView({{block: 'center'}}); \
         const r = x.getBoundingClientRect(), cx = r.left + r.width / 2, cy = r.top + r.height / 2; \
         return [[-21, 0], [21, 0], [0, -21], [0, 21]].every(([dx, dy]) => document.elementFromPoint(cx + dx, cy + dy) === x); }}); }})()"
    )
}

#[test]
fn small_checkboxes_take_a_44px_tap_on_a_phone() {
    let note = with(
        &said(),
        json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": "장보기\n\n- [ ] 사과\n- [x] 배\n- [ ] 감\n\n끝"}),
    );
    let rows = json!({"type": {"name": "독서", "kind": "note", "version": 1, "props": [{"name": "쪽", "format": "number"}, {"name": "다 읽음", "format": "check"}]},
        "total": 2, "items": [
            {"id": 11, "kind": "note", "title": "달까지 가자", "status": "active", "version": 4, "props": {"쪽": 120, "다 읽음": true}},
            {"id": 12, "kind": "note", "title": "사피엔스", "status": "active", "version": 2, "props": {}}]});
    let web = Web::start(
        board()
            .set("/item?id=42", note)
            .set("/links?id=42", no_links())
            .set("/types", json!([{"name": "독서", "kind": "note", "props": []}]))
            .set("/type/items?type=%EB%8F%85%EC%84%9C&limit=1000", rows),
    );
    let (item, table) = (web.body("/item/42"), web.body("/types/items?type=%EB%8F%85%EC%84%9C"));
    let mut c = Checks::new("browser_phone_taps.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 844).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&item, ""),
        "/types/items" => Answer::html(&table, ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    let mut a = Asserts::default();
    p.goto("https://engram.test/item/42");
    p.wait_shown(".val.md li.task input");
    a.eq(p.eval(&hit(".val.md li.task>input")), json!(true), "본문 할 일 상자의 눌리는 자리 44px");
    a.eq(
        // 줄 높이는 1lh 로 맞춰 43.98 처럼 소수로 나온다
        p.eval("[...document.querySelectorAll('.val.md li.task')].every(l => Math.round(l.getBoundingClientRect().height) >= 44)"),
        json!(true),
        "할 일 줄 높이 44px 이상(이웃 자리와 겹치지 않는다)",
    );
    a.eq(p.eval("document.documentElement.scrollWidth <= innerWidth"), json!(true), "노트: 가로로 넘치지 않는다");
    p.goto("https://engram.test/types/items?type=%EB%8F%85%EC%84%9C");
    p.wait_shown("table.ttable input[type=checkbox]");
    a.eq(p.eval(&hit("table.ttable input[type=checkbox]")), json!(true), "틀 표 체크 칸의 눌리는 자리 44px");
    a.eq(
        p.eval("[...document.querySelectorAll('table.ttable td')].every(t => Math.round(t.getBoundingClientRect().height) >= 44)"),
        json!(true),
        "틀 표의 칸 높이 44px 이상",
    );
    a.eq(p.eval("document.documentElement.scrollWidth <= innerWidth"), json!(true), "틀 표: 가로로 넘치지 않는다");
    a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "390: 작은 체크 상자");
}
