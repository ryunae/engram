//! 보드 편집기(`Editor`)의 화면 스크립트를 가짜 DOM 하네스(`common/editor_dom.js`)로 돌리는 시험의 앞쪽 절반이다
//! (`editor_test_typing_waits_for_the_answer` 까지). 뒤쪽은 `board_editor_dom_2.rs`.
//! 하네스는 Chrome 빈 탭에서 돈다(`common/editor_dom.rs`). 화면 HTML 은 Rust 화면이 그린다.
//!
//! 하네스와 상관없는 확인이 섞인 시험은 그 확인을 `board_editor.rs` 에 두고, 하네스 쪽만 같은 이름 뒤에 `_scene` 을 붙여 여기 둔다.

mod common;

use common::board::*;
use common::board3::*;
use common::editor_dom::*;
use common::{with, without};
use engram_testkit::time::Dt;
use engram_testkit::{Value, json};

fn at_page() -> String {
    format!("/?at={AT}")
}

/// `assertIn(x, list)`.
#[track_caller]
fn listed(list: &Value, x: &str) -> bool {
    list.as_array().unwrap_or_else(|| panic!("목록이 아니다: {list}")).contains(&json!(x))
}

/// `assertIn(part, text)`.
#[track_caller]
fn contains(text: &Value, part: &str) {
    let t = text.as_str().unwrap_or_else(|| panic!("글이 아니다: {text}"));
    assert!(t.contains(part), "{part:?} 이 {t:?} 에 없다");
}

#[test]
fn editor_test_card_moves_by_its_title_and_saves() {
    let out = scene_with(
        &at_page(),
        editor_routes().set("/prefs", json!({})),
        r#"
            answer(c => c.url === "/edit" ? [200, {}] : [404, {}]);
            const side = document.querySelector(".side"), spots = () => [...side.children].filter(x => x.dataset.order).map(x => x.dataset.order);
            const a = side.querySelector('[data-order="event"]'), b = side.querySelector('[data-order="routine"]');
            b.getBoundingClientRect = () => ({top: 0, height: 10});
            const start = spots();
            fire("pointerdown", a.querySelector(".md") ?? a.querySelector("ul") ?? a.querySelector("p"));
            const body = a.draggable;
            fire("pointerdown", a.querySelector("h2"));
            const title = a.draggable;
            fire("dragstart", a, {dataTransfer: {}});
            const dragging = a.classList.contains("dragging");
            fire("dragover", b, {clientY: 9});
            fire("dragend", a); await settle();
            return {start, body, title, dragging, after: spots(), done: a.classList.contains("dragging"), sent: calls.filter(c => c.url === "/edit")[0].body};"#,
        Value::Null,
        json!({}),
    );
    assert_eq!(out["start"].as_array().unwrap()[..2], [json!("event"), json!("routine")]);
    assert_eq!([&out["body"], &out["title"], &out["dragging"], &out["done"]], [false, true, true, false]);
    assert_eq!(out["after"].as_array().unwrap()[..2], [json!("routine"), json!("event")]);
    assert_eq!(out["sent"], json!({"op": "order", "name": "day_cards", "keys": out["after"]}));
}

#[test]
fn editor_test_tasks_page_adds_for_today() {
    let out = scene(
        "/tasks",
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 1, project: "가계 부"}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const form = document.querySelector("form.add"), out = {};
            await type(field(form, "title"), "편지 쓰기"); await submit(form);
            await type(field(form, "title"), "영수증 +가계 부"); out.seen = form.querySelector(".parse").textContent; await submit(form);
            await type(field(form, "title"), "다음 일 내일"); await submit(form);
            out.posts = calls.filter(c => c.url === "/edit").map(c => { const {request_id, ...b} = c.body; return b; });
            out.value = field(form, "title").value;
            return out;"#,
        json!({}),
    );
    assert_eq!(out["seen"], "Enter로 추가 '영수증' | 10/27(화) | +가계 부");
    assert_eq!(
        out["posts"],
        json!([{"op": "add", "title": "편지 쓰기", "day": "2026-10-27"},
                                    {"op": "add", "title": "영수증", "day": "2026-10-27", "project": "가계 부", "text": "영수증 +가계 부"},
                                    {"op": "add", "title": "다음 일", "day": "2026-10-28", "text": "다음 일 내일"}])
    );
    assert_eq!(out["value"], "");
}

#[test]
fn editor_test_add_box_reads_only_known_areas() {
    let out = scene(
        "/tasks",
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 1, project: null}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const form = document.querySelector("form.add"), out = {};
            await type(field(form, "title"), "병원 예약 @아버지 @개인 건강 @경술대표");
            out.seen = form.querySelector(".parse").textContent;
            await submit(form);
            out.posts = calls.filter(c => c.url === "/edit").map(c => { const {request_id, ...b} = c.body; return b; });
            return out;"#,
        json!({}),
    );
    assert_eq!(out["seen"], "Enter로 추가 '병원 예약 @경술대표' | 10/27(화) | @아버지 | @개인 건강");
    assert_eq!(
        out["posts"],
        json!([{"op": "add", "title": "병원 예약 @경술대표", "day": "2026-10-27", "areas": ["아버지", "개인 건강"],
                                     "text": "병원 예약 @아버지 @개인 건강 @경술대표"}])
    );
}

/// 고치기 칸의 영역 줄은 한 장 화면과 같은 HTML 이다(pages/item.rs 의 area_box, /edit?id= 의 area_box). `it` 은 붙은 영역, `choices` 는 고르기 목록.
fn area_box(it: Value, choices: Value) -> Value {
    common::Calls::new().ok("pages.area_box", json!([with(&json!({"id": 12}), it), choices]))
}

fn area(id: i64, name: &str, parent: Option<i64>) -> Value {
    with(&sub(id, name, "area"), json!({"parent_id": parent}))
}

#[test]
fn editor_test_area_buttons_in_the_row_editor() {
    let box_html = area_box(
        json!({"areas": [{"id": 14, "name": "개인 건강", "link_id": 9}, {"id": 15, "name": "건강", "link_id": null, "via": "engram"}]}),
        json!([area(13, "아버지", None), area(14, "개인 건강", None), area(15, "건강", None)]),
    );
    let out = scene(
        "/tasks",
        r#"
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects, area_box, made: ""}]
                      : c.url === "/edit" && c.body.op === "area" ? [200, {ok: true, link: 31}]
                      : c.url === "/edit" ? [200, {ok: true}] : c.url === "/here" ? [200, page] : [404, {}]);
            await click(row(12));
            const f = editor(), by = id => f.querySelectorAll("button.area").find(x => x.dataset.area === id), [a, b, c] = ["13", "14", "15"].map(by), out = {};
            out.shown = [a, b, c].map(x => [x.textContent, x.getAttribute("aria-pressed"), x.disabled]);
            out.said = f.querySelectorAll(".said").length;
            await click(a); await click(b);
            out.posts = calls.filter(c => c.url === "/edit").map(c => c.body);
            out.after = [a.getAttribute("aria-pressed"), a.dataset.link, b.getAttribute("aria-pressed"), b.dataset.link];
            const seen = calls.filter(c => c.url === "/here").length;
            await click(f.querySelector("[data-op=cancel]"));
            out.reloaded = calls.filter(c => c.url === "/here").length > seen;
            return out;"#,
        json!({"task": edit_task(), "projects": edit_projects(), "area_box": box_html}),
    );
    assert_eq!(out["shown"], json!([["아버지", "false", false], ["개인 건강", "true", false], ["건강", "true", true]]));
    assert_eq!(out["said"], 1, "알림 줄은 고치기 칸의 것 하나다");
    assert_eq!(out["posts"], json!([{"op": "area", "from": 12, "to": 13}, {"op": "unlink", "link": 9}]));
    assert_eq!(out["after"], json!(["true", "31", "false", ""]));
    assert_eq!(out["reloaded"], true);
}

/// 고치기 칸의 영역 칩도 한 장 화면과 같다: 큰 영역과 그 작은 영역은 한 묶음(.agrp), 작은 영역 칩은 제 이름만 보이고
/// 읽어 주는 이름은 「큰 > 작은」이다. 큰 영역이 앞에 없는 작은 영역은 「큰 > 작은」 그대로 따로 선다(pages/item.rs 의 area_box).
#[test]
fn editor_test_area_chips_group_under_big_area() {
    let box_html = area_box(
        json!({"areas": []}),
        json!([area(1, "큰 가", None), area(2, "작은 가", Some(1)), area(4, "큰 다", None), area(3, "작은 다", Some(4))]),
    );
    let out = scene(
        "/tasks",
        r#"
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects, area_box, made: ""}] : [404, {}]);
            await click(row(12));
            return [...editor().querySelectorAll(".agrp")].map(g => [...g.children].map(b => [b.textContent, b.getAttribute("aria-label")]));"#,
        json!({"task": edit_task(), "projects": edit_projects(), "area_box": box_html}),
    );
    assert_eq!(out, json!([[["큰 가", null], ["작은 가", "큰 가 > 작은 가"]], [["큰 다", null], ["작은 다", "큰 다 > 작은 다"]]]));
}

/// 영역이 많으면 고치기 칸에도 후보와 「영역 추가」, 고르는 칸이 선다. 사람 칩은 영역 칩 뒤, 「영역 추가」 앞이다.
/// 고르는 칸에서 붙인 영역은 칩 줄 끝(「영역 추가」 앞)에 「큰 > 작은」 칩으로 더해진다.
#[test]
fn editor_test_row_editor_area_picker() {
    let mut choices = vec![area(1, "큰 가", None)];
    choices.extend((2..=9).map(|i| area(i, &format!("작은 {i}"), Some(1))));
    let box_html = area_box(json!({"title": "API 붙이기", "areas": []}), Value::Array(choices));
    let task = with(&edit_task(), json!({"with": [{"id": 20, "name": "김원장", "subkind": "person", "link_id": 41}]}));
    let out = scene(
        "/tasks",
        r#"
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects, area_box, made: ""}]
                      : c.url === "/edit" && c.body.op === "area" ? [200, {ok: true, link: 77}] : c.url === "/here" ? [200, page] : [404, {}]);
            await click(row(12));
            const box = editor().querySelector(".areas"), kids = () => box.children.map(x => x.className || x.tagName), out = {};
            out.before = kids();
            await click(box.querySelector(".apanel").querySelectorAll("button.area").find(x => x.dataset.area === "5"));
            out.posts = calls.filter(c => c.url === "/edit").map(c => c.body);
            out.after = kids();
            const pinned = box.querySelectorAll(".agrp").at(-1).firstElementChild;
            out.pinned = [pinned.textContent, pinned.dataset.link, pinned.getAttribute("aria-pressed")];
            return out;"#,
        json!({"task": task, "projects": edit_projects(), "area_box": box_html}),
    );
    assert_eq!(out["before"], json!(["m", "area who", "aadd", "apanel"]), "후보가 없으면 칩 줄은 사람과 「영역 추가」뿐");
    assert_eq!(out["posts"], json!([{"op": "area", "from": 12, "to": 5}]));
    assert_eq!(out["after"], json!(["m", "area who", "agrp", "aadd", "apanel"]));
    assert_eq!(out["pinned"], json!(["큰 가 > 작은 5", "77", "true"]));
}

#[test]
fn editor_test_next_row_opens_after_an_area_click() {
    let box_html = area_box(json!({"areas": []}), json!([area(14, "아버지", None)]));
    let out = scene(
        "/tasks",
        r#"
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects, area_box, made: ""}]
                      : c.url === "/edit" ? [200, {ok: true, link: 31}] : c.url === "/here" ? [200, page.replaceAll('data-id="12"', 'data-id="9912"')] : [404, {}]);
            await click(row(12));
            await click(editor().querySelector("button.area"));
            await click(row(13));
            return [editor()?.row?.dataset.id ?? null, Boolean(row(12))];"#,
        json!({"task": edit_task(), "projects": edit_projects(), "area_box": box_html}),
    );
    assert_eq!(out, json!(["13", false]));
}

#[test]
fn editor_test_inbox_label_follows_the_areas() {
    let task = with(
        &edit_task(),
        json!({"project_id": null, "project": null, "areas": [{"id": 13, "name": "아버지", "link_id": 9, "via": null}]}),
    );
    let out = scene(
        "/tasks",
        r#"
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects, areas: [], made: ""}] : [404, {}]);
            await click(row(12));
            return editor().querySelector('option[value=""]').textContent;"#,
        json!({"task": task, "projects": edit_projects()}),
    );
    assert_eq!(out, "프로젝트 없음");
}

#[test]
fn editor_test_plus_reads_an_area_name_with_spaces() {
    let out = scene(
        "/tasks",
        r#"
            const form = document.querySelector("form.add");
            await type(field(form, "title"), "병원 예약 +개인 건강");
            return form.querySelector(".parse").textContent;"#,
        json!({}),
    );
    assert_eq!(out, "Enter로 추가 '병원 예약' | 10/27(화) | +개인 건강");
}

#[test]
fn editor_test_plus_suggests_projects() {
    let out = scene(
        "/tasks",
        r#"
            const form = document.querySelector("form.add"), i = field(form, "title"), out = {};
            const hints = () => form.querySelectorAll("button.sug").map(b => b.textContent);
            await type(i, "영수증 +"); out.all = hints();
            await type(i, "영수증 +가계"); out.some = hints();
            await click(form.querySelector("button.sug"));
            out.value = i.value; out.after = hints(); out.seen = form.querySelector(".parse").textContent;
            return out;"#,
        json!({}),
    );
    assert!(listed(&out["all"], "+가계 부"), "{}", out["all"]);
    assert!(!listed(&out["all"], "+아버지"), "{}", out["all"]);
    assert_eq!(out["some"], json!(["+가계 부"]));
    assert_eq!(out["value"], "영수증 +가계 부 ");
    assert_eq!(out["after"], json!([]));
    assert_eq!(out["seen"], "Enter로 추가 '영수증' | 10/27(화) | +가계 부");
}

#[test]
fn editor_test_at_suggests_areas() {
    let out = scene(
        "/tasks",
        r#"
            const form = document.querySelector("form.add"), i = field(form, "title"), out = {};
            const hints = () => form.querySelectorAll("button.sug").map(b => b.textContent);
            await type(i, "병원 @"); out.all = hints();
            await type(i, "병원 @건강"); out.some = hints();
            await press(i, "Tab");
            out.value = i.value;
            await type(i, "그냥 일"); out.none = hints();
            await type(i, "병원 @없는"); out.nothing = hints();
            return out;"#,
        json!({}),
    );
    assert_eq!(out["all"], json!(["@아버지", "@개인 건강"]));
    assert_eq!(out["some"], json!(["@개인 건강", "새 사람으로 추가", "새 장소로 추가"]));
    assert_eq!(out["value"], "병원 @개인 건강 ", "Tab 은 새로 만들기가 아니라 첫 후보를 넣는다");
    assert_eq!(out["none"], json!([]));
    assert_eq!(out["nothing"], json!(["새 사람으로 추가", "새 장소로 추가"]), "없는 이름이면 새 사람, 새 장소로 만들 단추만 나온다");
}

/// `Editor.hint_scene(names, words)`. 낱말마다 `[후보 단추 글들, 안내 글]`.
fn hint_scene(names: &[String], words: &[&str]) -> Vec<(Value, String)> {
    let rows: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(i, n)| listed_row(i as i64 + 1, n, json!({"last_at": format!("2026-11-{:02}T00:00:00+09:00", i + 1)})))
        .collect();
    let routes =
        editor_routes().set("/projects", json!(rows)).set("/projects?subkind=client", json!([])).set("/projects?subkind=repo", json!([]));
    let out = scene_with(
        "/tasks",
        routes,
        r#"
            const form = document.querySelector("form.add"), i = field(form, "title"), out = [];
            for (const w of words) {
                await type(i, w);
                out.push([form.querySelectorAll("button.sug").map(b => b.textContent), form.querySelector(".hints").textContent]);
            }
            return out;"#,
        Value::Null,
        json!({"words": words}),
    );
    out.as_array().unwrap().iter().map(|p| (p[0].clone(), p[1].as_str().unwrap().to_owned())).collect()
}

fn clients(marks: &str) -> Vec<String> {
    marks.chars().map(|n| format!("거래처 {n}")).collect()
}

#[test]
fn editor_test_hints_say_how_many_are_left() {
    let mut names = clients("가나다라마바사아");
    names.push("다른 일".into());
    let got = hint_scene(&names, &["영수증 +", "영수증 +거", "영수증 +다른"]);
    let [(recent, text), (seven, seven_text), (narrow, narrow_text)] = <[_; 3]>::try_from(got).unwrap();
    assert_eq!(recent, json!(["+다른 일", "+거래처 아", "+거래처 사", "+거래처 바", "+거래처 마", "+거래처 라"]));
    assert!(text.ends_with("외 3개 | 더 입력하세요"), "{text}");
    assert_eq!(seven[0], "+거래처 아");
    assert!(seven_text.ends_with("외 2개 | 더 입력하세요"), "{seven_text}");
    assert_eq!(narrow, json!(["+다른 일"]));
    assert!(!narrow_text.contains('외'), "{narrow_text}");
}

#[test]
fn editor_test_exactly_six_hints_leave_no_note() {
    let [(hints, text)] = <[_; 1]>::try_from(hint_scene(&clients("가나다라마바"), &["영수증 +"])).unwrap();
    assert_eq!(hints.as_array().unwrap().len(), 6);
    assert!(!text.contains("더 입력"), "{text}");
}

#[test]
fn editor_test_hints_put_names_starting_with_the_word_first() {
    let names = ["병원 일", "치과 병원", "우리 병원"].map(String::from);
    let [(hints, _)] = <[_; 1]>::try_from(hint_scene(&names, &["영수증 +병원"])).unwrap();
    assert_eq!(hints, json!(["+병원 일", "+우리 병원", "+치과 병원"]));
}

/// `Editor.wipe_scene(path, self.routes(), reply, steps)`. 부르는 시험이 모두 `self.routes()` 를 넘긴다.
fn wipe_scene(path: &str, reply: &Value, steps: &[&str]) -> Value {
    scene(
        path,
        r#"
            const w = () => document.querySelector(".wipe"), box = () => w().querySelector(".ask"), out = {};
            answer(c => c.url === "/edit" ? [200, {ok: true, ...reply, applied: c.body.apply === true}] : c.url === "/here" ? [200, page] : [404, {}]);
            for (const key of steps) {
                const sure = w().querySelector(".sure");
                if (sure && (key === "yes" || key === "all")) await type(sure, document.querySelector("h1").textContent);
                await click(w().querySelectorAll("button").find(b => b.dataset.wipe === key));
            }
            out.asked = box().textContent;
            out.hidden = box().hidden;
            out.keys = box().querySelectorAll("button").map(b => b.dataset.wipe);
            out.said = w().querySelector(".said").textContent;
            out.sent = calls.filter(c => c.url === "/edit").map(c => c.body);
            out.href = location.href;
            return out;"#,
        json!({"reply": reply, "steps": steps}),
    )
}

/// `Editor.PURGED`.
fn purged() -> Value {
    json!({"item": {"id": 42, "kind": "note", "title": "메모"}, "items": [42], "moved": [], "inside": 0, "counts": {"item_events": 3, "links": 1}})
}

#[test]
fn editor_test_purge_asks_first() {
    let out = wipe_scene("/item/42", &purged(), &["purge"]);
    assert_eq!(out["sent"], json!([{"op": "purge", "id": 42}]));
    contains(&out["asked"], "변경 기록 3줄과 연결 1개도 함께 사라져요");
    contains(&out["asked"], "되돌릴 수 없어요");
    contains(&out["asked"], "제목을 똑같이 입력");
    assert_eq!(out["keys"], json!(["yes", "no"]));
    assert_eq!(out["href"], "/here");
}

#[test]
fn editor_test_purge_needs_the_title_typed() {
    let out = scene(
        "/item/42",
        r#"
            const w = document.querySelector(".wipe"), hit = k => w.querySelectorAll("button").find(b => b.dataset.wipe === k);
            answer(c => c.url === "/edit" ? [200, {ok: true, ...reply, applied: c.body.apply === true}] : [200, page]);
            await click(hit("purge"));
            const sure = w.querySelector(".sure"), yes = hit("yes"), out = {off: yes.disabled};
            await type(sure, "다른 글");
            await click(yes);
            out.wrong = calls.filter(c => c.url === "/edit").length;
            await type(sure, document.querySelector("h1").textContent);
            out.on = !yes.disabled;
            await click(yes);
            out.sent = calls.filter(c => c.url === "/edit").length;
            return out;"#,
        json!({"reply": purged()}),
    );
    assert_eq!(out, json!({"off": true, "wrong": 1, "on": true, "sent": 2}));
}

#[test]
fn editor_test_purge_goes_back_to_the_list() {
    let out = wipe_scene("/item/42", &purged(), &["purge", "yes"]);
    assert_eq!(out["sent"], json!([{"op": "purge", "id": 42}, {"op": "purge", "id": 42, "apply": true}]));
    assert_eq!(out["href"], "/notes");
}

#[test]
fn editor_test_purge_cancel_sends_nothing_more() {
    let out = wipe_scene("/item/42", &purged(), &["purge", "no"]);
    assert_eq!(out["sent"].as_array().unwrap().len(), 1);
    assert_eq!(out["hidden"], true);
    assert_eq!(out["href"], "/here");
}

#[test]
fn editor_test_project_purge_offers_both_ways() {
    let reply =
        with(&purged(), json!({"item": {"id": 2, "kind": "project", "title": "가계 부"}, "items": [2], "moved": [7, 8], "inside": 2}));
    let out = wipe_scene("/project/2", &reply, &["purge"]);
    assert_eq!(out["keys"], json!(["yes", "all", "no"]));
    contains(&out["asked"], "안에 항목이 2개 있어요");
    let out = wipe_scene("/project/2", &reply, &["purge", "all"]);
    assert_eq!(
        out["sent"].as_array().unwrap().last().unwrap(),
        &json!({"op": "purge", "id": 2, "apply": true, "contents": true, "inside": 2})
    );
    assert_eq!(out["href"], "/projects");
    let out = wipe_scene("/project/2", &reply, &["purge", "yes"]);
    assert_eq!(out["sent"].as_array().unwrap().last().unwrap(), &json!({"op": "purge", "id": 2, "apply": true}));
}

#[test]
fn editor_test_clear_history_asks_first() {
    let reply = json!({"items": 1, "counts": {"items": 1, "item_events": 4, "trimmed": 1, "kept": 2, "documents": 0}});
    let out = wipe_scene("/item/42", &reply, &["clear"]);
    assert_eq!(out["sent"], json!([{"op": "clear", "id": 42}]));
    contains(&out["asked"], "이전 변경 기록 5줄을 지워요");
    contains(&out["asked"], "지금 값은 그대로예요");
    let out = wipe_scene("/item/42", &reply, &["clear", "yes"]);
    assert_eq!(out["sent"].as_array().unwrap().last().unwrap(), &json!({"op": "clear", "id": 42, "apply": true}));
    assert_eq!(out["said"], "변경 기록 5줄을 지웠어요");
}

#[test]
fn editor_test_clear_history_says_when_nothing_is_left() {
    let reply = json!({"items": 0, "counts": {"items": 0, "item_events": 0, "trimmed": 0, "kept": 2, "documents": 0}});
    let out = wipe_scene("/item/42", &reply, &["clear"]);
    assert_eq!(out["said"], "지울 기록이 없어요");
    assert_eq!(out["hidden"], true);
}

#[test]
fn editor_test_failed_preview_leaves_no_old_question() {
    let out = scene(
        "/item/42",
        r#"
            const w = document.querySelector(".wipe"), hit = k => w.querySelectorAll("button").find(b => b.dataset.wipe === k);
            let fail = false;
            answer(c => fail ? [504, {}] : [200, {ok: true, counts: {items: 1, item_events: 2, trimmed: 0, kept: 1, documents: 0}, applied: false}]);
            await click(hit("clear"));
            const open = w.querySelector(".ask").hidden;
            fail = true;
            await click(hit("purge"));
            return {open, hidden: w.querySelector(".ask").hidden, left: w.querySelector(".ask").querySelectorAll("button").length};"#,
        json!({}),
    );
    assert_eq!(out, json!({"open": false, "hidden": true, "left": 0}));
}

#[test]
fn editor_test_tab_moves_on_without_hints() {
    let out = scene(
        "/tasks",
        r#"
            const i = field(document.querySelector("form.add"), "title");
            await type(i, "그냥 일");
            const ev = fire("keydown", i, {key: "Tab"});
            return ev.defaultPrevented;"#,
        json!({}),
    );
    assert_eq!(out, false);
}

/// node 쪽(편집기의 「만든 날」 줄 자리)만. 나머지는 `board_editor.rs` 의 같은 이름 시험.
#[test]
fn editor_test_editor_shows_when_made_scene() {
    let out = scene(
        "/tasks",
        r#"
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects, made: "10/21 만든 날 | 13일 전 | mybot"}] : [404, {}]);
            await click(row(12));
            const f = editor(), first = f.querySelector("p.made");
            return [first.textContent, f.children[0] === first];"#,
        json!({"task": edit_task(), "projects": edit_projects()}),
    );
    assert_eq!(out, json!(["10/21 만든 날 | 13일 전 | mybot", true]));
}

#[test]
fn editor_test_add_box_reads_dates_projects_tags() {
    let words = [
        "내일 원장님 미팅 +병원 #확인필요",
        "다음 주 화요일 보고서",
        "다음주 보고서",
        "금요일 장보기",
        "목요일 회의",
        "11/4 치과",
        "1월 5일 신년 계획",
        "3일 후 정리",
        "2/30 이상한 날",
        "모레 3시 통화 #급함 #급함",
        "급여 신고 변경 @경술대표",
        "+병원 #태그",
        "우유 사기",
        "내일 테스트 +인박스 #확인필요",
    ];
    let out = scene(
        &at_page(),
        r#"
            const f = document.querySelector("form.add"), i = f.querySelector("input"), p = () => f.querySelector(".parse").textContent;
            const out = [];
            for (const text of words) { await type(i, text); out.push(p()); }
            await type(i, ""); out.push(p());
            return out;"#,
        json!({"words": words}),
    );
    assert_eq!(
        out,
        json!([
            "Enter로 추가 '원장님 미팅' | 10/30(금) | +병원 | #확인필요",
            "Enter로 추가 '보고서' | 11/3(화)",
            "Enter로 추가 '보고서' | 11/2(월)",
            "Enter로 추가 '장보기' | 10/30(금)",
            "Enter로 추가 '회의' | 11/5(목)",
            "Enter로 추가 '치과' | 11/4(수)",
            "Enter로 추가 '신년 계획' | 2027년 1/5(화)",
            "Enter로 추가 '정리' | 11/1(일)",
            "",
            "Enter로 추가 '3시 통화' | 10/31(토) | #급함",
            "",
            say("no_title"),
            "",
            "Enter로 추가 '테스트' | 10/30(금) | 인박스 | #확인필요",
            ""
        ])
    );
}

/// 할 일 칸의 반복 말(D-8272). 오늘은 10/29(목)이다. 첫 날짜는 기준 날부터 처음 맞는 날이고, 못 읽을 모양은 제목 그대로 둔다.
#[test]
fn editor_test_add_box_reads_repeat() {
    let words = [
        "매주 월 회의",
        "매달 10일 대금 납부",
        "매일 운동",
        "2주마다 청소 +병원",
        "매주 목 분리수거",
        "매달 29일 정산",
        "11/20 매달 5일 월세 12/31까지",
        "매주 화\u{b7}금 10번 스트레칭 #건강",
        "매달 31일 마감",
        "매달 월 회의",
        "매일유업 미팅",
        "0주마다 점검",
        "매주 10번 12/31까지 보고",
        "매달 3일 후 확인",
    ];
    let mut out = scene(
        &at_page(),
        r#"
            let reply = [200, {ok: true, item: {id: 95, project: null}}];
            answer(c => c.url === "/edit" ? reply : c.url === "/here" ? [200, page] : [404, {}]);
            const f = () => document.querySelector("form.add"), box = () => f().querySelector("input"), out = {seen: []};
            const sent = () => { const {request_id, ...b} = calls.filter(c => c.url === "/edit").at(-1).body; return b; };
            for (const text of words) { await type(box(), text); out.seen.push(f().querySelector(".parse").textContent); }
            await type(box(), words[1]); await submit(f());
            out.month = sent(); out.done = f().querySelector(".parse").textContent;
            await type(box(), words[0]); await submit(f()); out.week = sent();
            await type(box(), words[9]); await submit(f()); out.title = sent();
            reply = [400, {error: "bad_request", field: "repeat"}];
            await type(box(), "매주 13/1까지 회의"); await submit(f());
            out.bad = [sent().repeat, f().querySelector(".said").textContent, box().value];
            return out;"#,
        json!({"words": words}),
    );
    assert_eq!(
        out["seen"],
        json!([
            "Enter로 추가 '회의' | 11/2(월) | 반복 매주 월",
            "Enter로 추가 '대금 납부' | 11/10(화) | 반복 매달 10일",
            "Enter로 추가 '운동' | 10/29(목) | 반복 매일",
            "Enter로 추가 '청소' | 10/29(목) | 반복 2주마다 | +병원",
            "Enter로 추가 '분리수거' | 10/29(목) | 반복 매주 목",
            "Enter로 추가 '정산' | 10/29(목) | 반복 매달 29일",
            "Enter로 추가 '월세 12/31까지' | 12/5(토) | 반복 매달 5일",
            "Enter로 추가 '스트레칭' | 10/30(금) | 반복 매주 화\u{b7}금 10번 | #건강",
            "Enter로 추가 '마감' | 10/31(토) | 반복 매달 31일",
            "Enter로 추가 '월 회의' | 10/29(목) | 반복 매달",
            "",
            "",
            "",
            "Enter로 추가 '확인' | 11/1(일) | 반복 매달"
        ])
    );
    assert_eq!(pop(&mut out["month"], "text"), json!("매달 10일 대금 납부"), "원문은 그대로 남긴다");
    assert_eq!(out["month"], json!({"op": "add", "title": "대금 납부", "day": "2026-11-10", "repeat": "매달"}));
    assert_eq!(out["done"], "추가했어요. '대금 납부' | 11/10(화) | 반복 매달 10일");
    assert_eq!(out["week"], json!({"op": "add", "title": "회의", "day": "2026-11-02", "repeat": "매주 월", "text": "매주 월 회의"}));
    assert_eq!(out["title"], json!({"op": "add", "title": "월 회의", "day": AT, "repeat": "매달", "text": "매달 월 회의"}));
    assert_eq!(out["bad"], json!(["매주 13/1까지", say("bad_repeat"), "매주 13/1까지 회의"]));
}

#[test]
fn editor_test_add_box_sends_what_it_read() {
    let out = scene(
        &at_page(),
        r#"
            const out = {}, form = () => document.querySelector("form.add"), posts = () => calls.filter(c => c.url === "/edit");
            let reply = [409, {error: "unknown_project", candidates: [{id: 3, name: "병원 마케팅"}, {id: 4, name: "병원A"}]}];
            answer(c => c.url === "/edit" ? reply : c.url === "/here" ? [200, page] : [404, {}]);
            let i = form().querySelector("input");
            await type(i, "내일 원장님 미팅 +벙원 #확인필요");
            out.kept = await submit(form());
            out.miss = [form().querySelector(".said").textContent, i.value];
            const rid = posts()[0].body.request_id;
            await type(i, "내일 원장님 미팅 +병원 #확인필요");
            reply = [200, {ok: true, item: {id: 99, project: "병원 마케팅"}}];
            await submit(form());
            out.body = posts().at(-1).body;
            out.sameRid = out.body.request_id === rid;
            out.done = [form().querySelector(".parse").textContent, form().querySelector("input").value];
            i = form().querySelector("input");
            await type(i, "급여 신고 변경 @경술대표");
            await submit(form());
            out.person = posts().at(-1).body;
            out.quiet = form().querySelector(".parse").textContent;
            i = form().querySelector("input");
            await type(i, "내일 +병원");
            await submit(form());
            out.noTitle = [form().querySelector(".said").textContent, posts().length];
            reply = [409, {error: "unknown_project", project: "<Engram>", candidates: []}];
            await type(i, "내일 테스트 +<Engram>");
            await submit(form());
            out.none = form().querySelector(".said").textContent;
            reply = [200, {ok: true, item: {id: 100, project: null}}];
            await type(i, "내일 테스트 +인박스 #확인필요");
            await submit(form());
            out.inbox = posts().at(-1).body;
            return out;"#,
        json!({}),
    );
    assert_eq!(out["kept"], true);
    assert_eq!(
        out["miss"],
        json!([
            "'벙원' 프로젝트가 없어요. 아래 후보를 누르면 그 프로젝트에 추가해요. 병원 마케팅 병원A",
            "내일 원장님 미팅 +벙원 #확인필요"
        ])
    );
    assert_eq!(
        without(&out["body"], "request_id"),
        json!({"op": "add", "title": "원장님 미팅", "text": "내일 원장님 미팅 +병원 #확인필요", "day": "2026-10-30",
                      "project": "병원", "tags": ["확인필요"]})
    );
    assert_eq!(out["sameRid"], true);
    assert_eq!(out["done"], json!(["추가했어요. '원장님 미팅' | 10/30(금) | +병원 마케팅 | #확인필요", ""]));
    assert_eq!(without(&out["person"], "request_id"), json!({"op": "add", "title": "급여 신고 변경 @경술대표", "day": AT}));
    assert_eq!(out["quiet"], "");
    assert_eq!(out["noTitle"], json!([say("no_title"), 3]));
    assert_eq!(out["none"], "'<Engram>' 프로젝트가 없어요. +이름을 지우면 프로젝트 없이 추가해요.");
    assert_eq!(
        without(&out["inbox"], "request_id"),
        json!({"op": "add", "title": "테스트", "day": "2026-10-30", "project_id": null, "tags": ["확인필요"],
                      "text": "내일 테스트 +인박스 #확인필요"})
    );
    let inbox = scene(
        "/inbox",
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 5}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const f = document.querySelector("form.add"), i = f.querySelector("input");
            await type(i, "보고서 정리 #메모"); const said = f.querySelector(".parse").textContent;
            await submit(f);
            const b = calls.filter(c => c.url === "/edit")[0].body; delete b.request_id;
            return [said, b];"#,
        json!({}),
    );
    assert_eq!(
        inbox,
        json!(["Enter로 추가 '보고서 정리' | 날짜 없음 | #메모",
                             {"op": "add", "title": "보고서 정리", "tags": ["메모"], "text": "보고서 정리 #메모"}])
    );
}

#[test]
fn editor_test_add_box_reads_project_names_with_spaces() {
    let reels = "리본스튜디오 프로토타입 테스트";
    let routes = editor_routes()
        .set("/projects", json!([listed_row(1, "engram", json!({})), listed_row(3, reels, json!({})), listed_row(4, "리본", json!({}))]));
    let words = [
        format!("+{reels} @양산점 김안라 직접지정 수업 추가 오류"),
        format!("내일 +{}, 문구 #확인필요", reels.to_uppercase()),
        "+리본 스튜디오 정리".into(),
        "+리본스튜디오 프로토타입 다듬기".into(),
    ];
    let out = scene_with(
        &at_page(),
        routes,
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 99, project: reels}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const form = () => document.querySelector("form.add"), parse = () => form().querySelector(".parse").textContent, out = [];
            for (const text of words) { await type(form().querySelector("input"), text); out.push(parse()); }
            await type(form().querySelector("input"), words[0]);
            await submit(form());
            const b = calls.filter(c => c.url === "/edit")[0].body; delete b.request_id;
            return [out, b];"#,
        Value::Null,
        json!({"reels": reels, "words": words}),
    );
    assert_eq!(
        out[0],
        json!([
            format!("Enter로 추가 '@양산점 김안라 직접지정 수업 추가 오류' | 10/29(목) | +{reels}"),
            format!("Enter로 추가 '문구' | 10/30(금) | +{reels} | #확인필요"),
            "Enter로 추가 '스튜디오 정리' | 10/29(목) | +리본",
            "Enter로 추가 '프로토타입 다듬기' | 10/29(목) | +리본스튜디오"
        ])
    );
    assert_eq!(
        out[1],
        json!({"op": "add", "title": "@양산점 김안라 직접지정 수업 추가 오류", "day": AT, "project": reels,
                              "text": format!("+{reels} @양산점 김안라 직접지정 수업 추가 오류")})
    );
}

#[test]
fn editor_test_review_buttons_send_project_ops() {
    let old = Dt::now_kst().days(-30).fmt("%Y-%m-%dT%H:%M:%S+09:00");
    let routes = editor_routes()
        .set("/projects", json!([listed_row(1, "engram", json!({"last_at": old})), listed_row(2, "가계 부", json!({"last_at": old}))]));
    let out = scene_with(
        "/projects",
        routes,
        r#"
            let reply = [200, {ok: true, item: {id: 30}}];
            answer(c => c.url === "/edit" ? reply : c.url === "/here" ? [200, page] : [404, {}]);
            const btn = (pid, act) => document.querySelector(`li[data-pid="${pid}"]`).querySelector(`button[data-rv="${act}"]`);
            const posts = () => calls.filter(c => c.url === "/edit").map(c => c.body), out = {};
            await click(btn(1, "keep"));
            reply = [409, {error: "no_stage"}];
            await click(btn(2, "hold"));
            out.said = document.querySelector(".card.review").querySelector(".said").textContent;
            reply = [200, {ok: true, item: {id: 2}}];
            await click(btn(2, "finish"));
            out.posts = posts();
            out.loads = calls.filter(c => c.url === "/here").length;
            return out;"#,
        Value::Null,
        json!({}),
    );
    let mut posts = out["posts"].as_array().unwrap().clone();
    assert_eq!(posts.len(), 3);
    assert_rid(&pop(&mut posts[0], "request_id"));
    assert_eq!(json!(posts), json!([{"op": "keep", "id": 1}, {"op": "hold", "id": 2}, {"op": "finish", "id": 2}]));
    assert_eq!(out["said"], say("no_stage"));
    assert_eq!(out["loads"], 2);
}

#[test]
fn editor_test_work_log_box_sends_on_cmd_enter() {
    let routes = editor_routes()
        .set("/item?id=12", with(&item(12, "API 붙이기", json!({})), json!({"project_id": 1, "body_parts": 1, "body_part": 1})))
        .set("/links?id=12", no_links())
        .set("/journal?id=12", json!([]));
    let mut out = scene_with(
        "/item/12",
        routes,
        r#"
            let reply = [200, {ok: true, item: {id: 90}}];
            answer(c => c.url === "/edit" ? reply : c.url === "/here" ? [200, page] : [404, {}]);
            const box = () => document.querySelector("form.log"), area = () => box().querySelector("textarea");
            const posts = () => calls.filter(c => c.url === "/edit").map(c => c.body), out = {};
            await type(area(), "화면 고침\n버튼 둘");
            fire("keydown", area(), {key: "Enter"}); await settle();
            out.plainEnter = posts().length;
            const ev = fire("keydown", area(), {key: "Enter", metaKey: true}); await settle();
            out.prevented = ev.defaultPrevented;
            out.first = posts()[0];
            out.cleared = area().value;
            await type(area(), "두 번째");
            reply = [422, {error: "secret"}];
            await submit(box());
            out.said = box().querySelector(".said").textContent;
            out.kept = area().value;
            out.second = posts()[1];
            return out;"#,
        Value::Null,
        json!({}),
    );
    assert_eq!(out["plainEnter"], 0);
    assert_eq!(out["prevented"], true);
    assert_rid(&pop(&mut out["first"], "request_id"));
    assert_eq!(out["first"], json!({"op": "log", "id": 12, "log": "화면 고침\n버튼 둘"}));
    assert_eq!(out["cleared"], "");
    assert_eq!(without(&out["second"], "request_id"), json!({"op": "log", "id": 12, "log": "두 번째"}));
    assert_eq!((&out["said"], &out["kept"]), (&json!(say("secret")), &json!("두 번째")));
}

/// node 쪽(노트 칸에서 태그를 골라 보내기)만. 나머지는 `board_editor.rs` 의 같은 이름 시험.
#[test]
fn editor_test_note_box_picks_tags_and_sends_scene() {
    let mut out = scene(
        "/notes",
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 91}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const f = () => document.querySelector("form.note"), area = () => f().querySelector("textarea");
            const pressed = () => [...f().querySelectorAll("button.nt")].filter(x => x.getAttribute("aria-pressed") === "true").map(x => x.dataset.tag);
            const out = {start: pressed()};
            await click(f().querySelector('button.nt[data-tag="지식"]'));
            await click(f().querySelector('button.nt[data-tag="메모"]'));
            out.picked = pressed();
            await type(area(), "개념 정리\n본문 한 줄");
            fire("keydown", area(), {key: "Enter", ctrlKey: true}); await settle();
            out.body = calls.filter(c => c.url === "/edit")[0].body;
            out.cleared = area().value;
            return out;"#,
        json!({}),
    );
    assert_eq!((&out["start"], &out["picked"]), (&json!(["메모"]), &json!(["지식"])));
    assert_rid(&pop(&mut out["body"], "request_id"));
    assert_eq!(out["body"], json!({"op": "note", "log": "개념 정리\n본문 한 줄", "tags": ["지식"]}));
    assert_eq!(out["cleared"], "");
}

/// `Editor.TAGS`.
fn tags() -> Value {
    let rows: Vec<Value> = [("가게", 9), ("카페", 3), ("까페", 1)]
        .iter()
        .map(|(tag, n)| json!({"tag": tag, "n": n, "notes": n, "tasks": 0, "events": 0, "protected": false}))
        .collect();
    json!({"tags": rows, "aliases": [], "ops": []})
}

fn tags_scene(scenario: &str) -> Value {
    scene_with("/tags", editor_routes().set("/tags", tags()), scenario, Value::Null, json!({}))
}

#[test]
fn editor_test_tags_box_merges_into_the_most_used_pick() {
    let out = tags_scene(&tick(
        r#"
            tick("카페"); tick("가게"); tick("까페");
            const hint = f.querySelector("[name=target]").placeholder, picked = f.querySelector(".picked").textContent;
            await look();
            return {hint, picked, sent: posts()[0], said: f.querySelector(".said").textContent, ready: !f.querySelector(".ask").hidden};"#,
    ));
    contains(&out["hint"], "가게");
    contains(&out["picked"], "3개");
    assert_eq!(out["sent"], json!({"op": "tags", "tag_op": "merge", "names": ["가게", "카페", "까페"], "target": "가게"}));
    contains(&out["said"], "카페, 까페 -> 가게");
    assert_eq!(out["ready"], true);
}

#[test]
fn editor_test_tags_box_says_what_is_missing() {
    let out = tags_scene(&tick(
        r#"
            tick("카페"); await look();
            return {said: f.querySelector(".said").textContent, sent: posts().length};"#,
    ));
    assert_eq!(out, json!({"said": "합칠 태그를 2개 이상 선택하거나 이름을 입력해 주세요", "sent": 0}));
}

#[test]
fn editor_test_tags_box_drops_the_preview_when_the_picks_change() {
    let out = tags_scene(&tick(
        r#"
            tick("카페"); tick("까페"); await look();
            const before = f.querySelector(".ask").hidden;
            tick("가게");
            return {before, after: f.querySelector(".ask").hidden, said: f.querySelector(".said").textContent};"#,
    ));
    assert_eq!(out, json!({"before": false, "after": true, "said": ""}));
}

#[test]
fn editor_test_tags_box_hides_the_name_when_deleting() {
    let out = tags_scene(&tick(
        r#"
            const s = f.querySelector("select"); s.value = "delete"; fire("input", s);
            tick("까페"); await look();
            return {hidden: f.querySelector("[name=target]").hidden, sent: posts()[0], said: f.querySelector(".said").textContent};"#,
    ));
    assert_eq!(out["hidden"], true);
    assert_eq!(out["sent"], json!({"op": "tags", "tag_op": "delete", "names": ["까페"]}));
    contains(&out["said"], "항목 4개");
}

#[test]
fn editor_test_event_box_reads_day_and_time() {
    let words = [
        "15:00 원장님 미팅",
        "11/4 14:30-15:30 치과",
        "금요일 종일 워크숍",
        "오후 3시 회의",
        "3시 30분 통화",
        "16:00-15:00 거꾸로",
        "25:00 이상한 시각",
        "내일 10:00",
        "그냥 할 말",
    ];
    let mut out = scene(
        &at_page(),
        r#"
            let reply = [200, {ok: true, item: {id: 92}}];
            answer(c => c.url === "/edit" ? reply : c.url === "/here" ? [200, page] : [404, {}]);
            const f = () => document.querySelector("form.evadd"), box = () => f().querySelector("input"), out = {seen: []};
            for (const text of words) { await type(box(), text); out.seen.push(f().querySelector(".parse").textContent); }
            await type(box(), "내일 오후 3시 반 원장님 미팅");
            await submit(f());
            out.sent = calls.filter(c => c.url === "/edit").at(-1).body;
            out.done = [f().querySelector(".parse").textContent, box().value];
            reply = [400, {error: "bad_request", field: "ends_at"}];
            await type(box(), "치과");
            await submit(f());
            out.said = f().querySelector(".said").textContent;
            return out;"#,
        json!({"words": words}),
    );
    assert_eq!(
        out["seen"],
        json!([
            "Enter로 추가 '원장님 미팅' | 10/29(목) 15:00",
            "Enter로 추가 '치과' | 11/4(수) 14:30~15:30",
            "Enter로 추가 '워크숍' | 10/30(금) 종일",
            "Enter로 추가 '회의' | 10/29(목) 15:00",
            "Enter로 추가 '통화' | 10/29(목) 03:30",
            "Enter로 추가 '16:00-15:00 거꾸로' | 10/29(목) 종일",
            "Enter로 추가 '25:00 이상한 시각' | 10/29(목) 종일",
            say("no_ev_title"),
            "Enter로 추가 '그냥 할 말' | 10/29(목) 종일"
        ])
    );
    assert_rid(&pop(&mut out["sent"], "request_id"));
    assert_eq!(
        out["sent"],
        json!({"op": "event", "title": "원장님 미팅", "day": "2026-10-30", "starts_at": "15:30",
                                   "text": "내일 오후 3시 반 원장님 미팅"})
    );
    assert_eq!(out["done"], json!(["추가했어요. '원장님 미팅' | 10/30(금) 15:30", ""]));
    assert_eq!(out["said"], say("bad_time"));
}

/// 여러 날 일정: `~날짜 [시각]` 낱말이 끝 날짜와 끝 시각이다. 끝 날짜가 앞서면 서버의 bad_request(end_day)를 쉬운 말로 보인다.
#[test]
fn editor_test_event_box_reads_end_day() {
    let words = ["12/11 15:00 케니스테이 ~12/13 11:00", "내일 워크숍 ~모레", "내일 오후 3시 행사 ~모레 오전 10시"];
    let mut out = scene(
        &at_page(),
        r#"
            let reply = [200, {ok: true, item: {id: 93}}];
            answer(c => c.url === "/edit" ? reply : c.url === "/here" ? [200, page] : [404, {}]);
            const f = () => document.querySelector("form.evadd"), box = () => f().querySelector("input"), out = {seen: []};
            for (const text of words) { await type(box(), text); out.seen.push(f().querySelector(".parse").textContent); }
            await type(box(), words[0]);
            await submit(f());
            out.sent = calls.filter(c => c.url === "/edit").at(-1).body;
            reply = [400, {error: "bad_request", field: "end_day"}];
            await type(box(), "모레 행사 ~내일");
            await submit(f());
            out.bad = calls.filter(c => c.url === "/edit").at(-1).body.end_day;
            out.said = f().querySelector(".said").textContent;
            return out;"#,
        json!({"words": words}),
    );
    assert_eq!(
        out["seen"],
        json!([
            "Enter로 추가 '케니스테이' | 12/11(금) 15:00 ~ 12/13(일) 11:00",
            "Enter로 추가 '워크숍' | 10/30(금) 종일 ~ 10/31(토)",
            "Enter로 추가 '행사' | 10/30(금) 15:00 ~ 10/31(토) 10:00"
        ])
    );
    assert_rid(&pop(&mut out["sent"], "request_id"));
    assert_eq!(
        out["sent"],
        json!({"op": "event", "title": "케니스테이", "day": "2026-12-11", "starts_at": "15:00", "ends_at": "11:00",
               "end_day": "2026-12-13", "text": "12/11 15:00 케니스테이 ~12/13 11:00"})
    );
    assert_eq!(out["bad"], json!("2026-10-30"));
    assert_eq!(out["said"], say("bad_range"));
}

/// 반복 일정(055): 「매주」 같은 낱말과 바로 뒤의 요일·끝을 반복 글로 떼어 그대로 보낸다(뜻은 서버가 읽는다).
/// 못 읽는 반복이면 서버의 bad_request(repeat)를 쉬운 말로 보인다.
#[test]
fn editor_test_event_box_reads_repeat() {
    let words = ["12/1 10:00 주간 회의 매주 화목 12/31까지", "내일 격주 독서 모임 15:00", "12/25 매년 성탄절", "내일 매일유업 미팅"];
    let mut out = scene(
        &at_page(),
        r#"
            let reply = [200, {ok: true, item: {id: 94}}];
            answer(c => c.url === "/edit" ? reply : c.url === "/here" ? [200, page] : [404, {}]);
            const f = () => document.querySelector("form.evadd"), box = () => f().querySelector("input"), out = {seen: []};
            for (const text of words) { await type(box(), text); out.seen.push(f().querySelector(".parse").textContent); }
            await type(box(), words[0]);
            await submit(f());
            out.sent = calls.filter(c => c.url === "/edit").at(-1).body;
            reply = [400, {error: "bad_request", field: "repeat"}];
            await type(box(), "내일 회의 매달 월");
            await submit(f());
            out.bad = calls.filter(c => c.url === "/edit").at(-1).body.repeat;
            out.said = f().querySelector(".said").textContent;
            return out;"#,
        json!({"words": words}),
    );
    assert_eq!(
        out["seen"],
        json!([
            "Enter로 추가 '주간 회의' | 12/1(화) 10:00 | 반복 매주 화목 12/31까지",
            "Enter로 추가 '독서 모임' | 10/30(금) 15:00 | 반복 격주",
            "Enter로 추가 '성탄절' | 12/25(금) 종일 | 반복 매년",
            "Enter로 추가 '매일유업 미팅' | 10/30(금) 종일"
        ])
    );
    assert_rid(&pop(&mut out["sent"], "request_id"));
    assert_eq!(
        out["sent"],
        json!({"op": "event", "title": "주간 회의", "day": "2026-12-01", "starts_at": "10:00", "repeat": "매주 화목 12/31까지",
               "text": "12/1 10:00 주간 회의 매주 화목 12/31까지"})
    );
    assert_eq!(out["bad"], json!("매달 월"));
    assert_eq!(out["said"], say("bad_repeat"));
}

/// node 쪽(새 프로젝트 칸과 프로젝트 칸 고치기)만. 나머지는 `board_editor.rs` 의 같은 이름 시험.
#[test]
fn editor_test_project_boxes_create_and_edit_scene() {
    let mut made = scene(
        "/projects?kind=client", // 종류는 탭이 정한다(2026-11-09). 예전에는 만들기 칸의 고르기 칸에서 골랐다
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 77}}] : [404, {}]);
            const f = document.querySelector("form.pnew");
            await type(f.querySelector("input"), "새 일감");
            await submit(f);
            return [calls.filter(c => c.url === "/edit")[0].body, location.href];"#,
        json!({}),
    );
    assert_rid(&pop(&mut made[0], "request_id"));
    assert_eq!(made, json!([{"op": "pnew", "pname": "새 일감", "subkind": "client"}, "/project/77"]));
    // /write 의 「원고 만들기」는 틀 「원고」를 함께 보내고 새 원고 화면으로 간다(ENG-35)
    let mut book = scene_with(
        "/write",
        editor_routes().set("/projects?all=1", json!([])),
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 78}}] : [404, {}]);
            const f = document.querySelector("form.pnew");
            await type(f.querySelector("input"), "겨울 소설");
            await submit(f);
            return [calls.filter(c => c.url === "/edit")[0].body, location.href];"#,
        Value::Null,
        json!({}),
    );
    assert_rid(&pop(&mut book[0], "request_id"));
    assert_eq!(book, json!([{"op": "pnew", "pname": "겨울 소설", "subkind": "project", "type": "원고"}, "/write/78"]));
    let hub = json!({"name": "client-hub", "statuses": [{"value": "활성", "stage": "진행중"}, {"value": "일시중지", "stage": "보류"}]});
    let head = with(&project()["project"], json!({"type": "client-hub", "status": "활성", "due": "2026-11-30", "summary": "요약 한 줄"}));
    let routes = editor_routes()
        .set("/project?id=2", with(&project(), json!({"project": head})))
        .set("/changes?id=2&limit=20", json!([]))
        .set("/types", json!([hub]));
    let out = scene_with(
        "/project/2",
        routes,
        &live(
            r#"
            let reply = [200, {ok: true, item: {id: 2, version: 2}}];
            answer(c => c.url === "/edit" ? reply : [404, {}]);
            const f = () => document.querySelector("form.pedit"), out = {};
            const s = fieldOf(f(), "status");
            out.options = [...s.querySelectorAll("option")].map(o => [o.textContent, o.defaultSelected === true]);
            await click(cellOf(f(), "status"));
            s.value = "일시중지";
            fire("change", s);
            await settle();
            out.shown = cellOf(f(), "status").textContent;
            await click(cellOf(f(), "due"));
            await click(f().querySelector("button.clear"));
            out.due = cellOf(f(), "due").textContent;
            out.sent = posts();
            reply = [409, {error: "alias_taken"}];
            await edit(f(), "pname", "engram");
            out.taken = [f().querySelector(".said").textContent, fieldOf(f(), "pname").hidden];
            return out;"#,
        ),
        Value::Null,
        json!({}),
    );
    assert_eq!(out["options"], json!([["활성", true], ["일시중지", false]]));
    assert_eq!(
        out["sent"],
        json!([{"op": "pset", "id": 2, "version": 1, "status": "일시중지"}, {"op": "pset", "id": 2, "version": 2, "due": null}])
    );
    assert_eq!(out["shown"], "일시중지");
    assert_eq!(out["due"], "없음");
    assert_eq!(out["taken"], json!([say("alias_taken"), false]));
}

#[test]
fn editor_test_task_editor_sends_body_and_tags() {
    let task = json!({"task": {"id": 12, "version": 4, "title": "API 붙이기", "day": AT, "status": "todo", "project_id": null, "project": null,
                               "body": "처음 본문", "tags": ["급함"]}, "projects": [], "made": ""});
    let out = scene(
        "/tasks",
        r##"
            let form = task;
            answer(c => c.url === "/edit?id=12" ? [200, form] : c.url === "/edit" ? [200, {ok: true, item: {...form.task, version: 5}}]
                        : c.url === "/here" ? [200, page] : [404, {}]);
            await click(row(12));
            const f = editor(), out = {body: field(f, "body").value, tags: field(f, "tag_list").value};
            field(f, "body").value = "고친 본문\n둘째 줄"; field(f, "tag_list").value = "#급함, 회의 회의";
            await submit(f);
            out.sent = calls.filter(c => c.url === "/edit").map(c => c.body);
            form = {...task, task: {...task.task, body: null}};
            await click(row(12));
            out.locked = [field(editor(), "body").disabled, field(editor(), "body").placeholder];
            return out;"##,
        json!({"task": task}),
    );
    assert_eq!((&out["body"], &out["tags"]), (&json!("처음 본문"), &json!("급함")));
    assert_eq!(out["sent"], json!([{"op": "set", "id": 12, "version": 4, "body": "고친 본문\n둘째 줄", "tag_list": ["급함", "회의"]}]));
    assert_eq!(out["locked"], json!([true, say("long_body")]));
}

/// node 쪽(노트·일정 칸 고치기와 취소)만. 나머지는 `board_editor.rs` 의 같은 이름 시험.
#[test]
fn editor_test_note_and_event_pages_edit_and_toss_scene() {
    let event = with(
        &item(60, "원장님 미팅", json!({"kind": "event", "status": "active", "day": AT})),
        json!({"starts_at": "15:00:00", "ends_at": null, "project_id": null, "body_parts": 1, "body_part": 1}),
    );
    let routes = || editor_routes().set("/item?id=60", event.clone()).set("/links?id=60", no_links());
    let out = scene_with(
        "/item/42",
        routes(),
        &live(
            r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 42, version: 2}}] : [404, {}]);
            const f = () => document.querySelector("form.iedit"), out = {};
            await edit(f(), "tag_list", "회고, 지식");
            await edit(f(), "body", "새 본문");
            await click(document.querySelector('button[data-iop="drop"]'));
            out.sent = posts();
            return out;"#,
        ),
        Value::Null,
        json!({}),
    );
    assert_eq!(
        out["sent"],
        json!([{"op": "iset", "id": 42, "version": 1, "tag_list": ["회고", "지식"]},
                                   {"op": "iset", "id": 42, "version": 2, "body": "새 본문"},
                                   {"op": "drop", "id": 42, "version": 2}])
    );
    let ev = scene_with(
        "/item/60",
        routes(),
        &live(
            r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 60, version: 2}}] : [404, {}]);
            const f = document.querySelector("form.iedit");
            const out = [...f.querySelectorAll("[name]")].map(x => [x.name, x.value]);
            await edit(f, "starts", "");
            await edit(f, "ends", "16:00");
            await edit(f, "end_day", "2099-01-02");
            return [out, posts()];"#,
        ),
        Value::Null,
        json!({}),
    );
    assert_eq!(
        ev[0],
        json!([
            ["title", "원장님 미팅"],
            ["day", AT],
            ["starts", "15:00"],
            ["tz", ""],
            ["end_day", ""],
            ["ends", ""],
            ["repeat", ""],
            ["body", ""],
            ["tag_list", ""]
        ])
    );
    assert_eq!(
        ev[1],
        json!([{"op": "iset", "id": 60, "version": 1, "starts": null}, {"op": "iset", "id": 60, "version": 2, "ends": "16:00"},
               {"op": "iset", "id": 60, "version": 2, "end_day": "2099-01-02"}])
    );
}

/// 반복 일정(055)의 회차 단추. 되살리기는 unskip 하나, 「이 날만 수정」는 detach 로 만든 뒤 skip 으로 뺀다.
/// 뒤 절반이 실패하면 쉬운 말로 알리고, 다시 누르면 또 만들지 않고 빼기만 다시 보낸다.
#[test]
fn editor_test_repeat_occurrence_buttons() {
    let event = with(
        &item(60, "주간 회의", json!({"kind": "event", "status": "active", "day": AT})),
        json!({"starts_at": "15:00:00", "ends_at": null, "project_id": null, "body_parts": 1, "body_part": 1,
               "repeat": {"every": "week", "skip": ["2026-11-05"]}}),
    );
    let routes = editor_routes().set("/item?id=60", event).set("/links?id=60", no_links());
    let mut out = scene_with(
        "/item/60",
        routes,
        &live(
            r#"
            const out = {}, box = document.querySelector(".occ"), said = () => document.querySelector(".occsaid").textContent;
            let reply = c => [200, {ok: true, item: {id: 60, version: 2}}];
            answer(c => c.url === "/edit" ? reply(c) : c.url === "/here" ? [200, page] : [404, {}]);
            out.label = box.querySelector("button").textContent;
            await click(box.querySelector("button"));
            out.back = posts();
            // 달력의 펼친 줄에 있는 단추와 같은 모양을 넣어 본다
            const b = document.createElement("button");
            b.dataset.occ = "detach"; b.dataset.id = "60"; b.dataset.day = "2026-11-12";
            document.querySelector(".occ").append(b);
            reply = c => c.body.op === "detach" ? [200, {ok: true, item: {id: 77}}] : [409, {error: "version_conflict"}];
            const n = posts().length;
            await click(b);
            out.said = said();
            await click(b);
            out.split = posts().slice(n);
            return out;"#,
        ),
        Value::Null,
        json!({}),
    );
    assert_eq!(out["label"], "11/5(목) 복원");
    assert_eq!(out["back"], json!([{"op": "unskip", "id": 60, "day": "2026-11-05"}]));
    assert_eq!(out["said"], say("version_conflict"));
    assert_rid(&pop(&mut out["split"][0], "request_id"));
    assert_eq!(
        out["split"],
        json!([{"op": "detach", "id": 60, "day": "2026-11-12"}, {"op": "skip", "id": 60, "day": "2026-11-12"},
               {"op": "skip", "id": 60, "day": "2026-11-12"}])
    );
}

/// 달력에서 펼친 일정의 메모 칸과 「할 일 더하기」. 메모는 본문을 iset 으로 보내고, 판이 어긋나면 쓴 글을 두고 새 판으로 다시 보낸다.
/// 할 일은 add 로 만든 뒤 attach 로 일정에 잇는다. 잇기가 실패한 뒤 다시 누르면 또 만들지 않는다.
#[test]
fn editor_test_calendar_memo_and_task_forms() {
    let event = with(
        &item(60, "주간 회의", json!({"kind": "event", "status": "active", "day": AT})),
        json!({"starts_at": "15:00:00", "ends_at": null, "project_id": null, "body_parts": 1, "body_part": 1}),
    );
    let routes = editor_routes().set("/item?id=60", event).set("/links?id=60", no_links());
    let mut out = scene_with(
        "/item/60",
        routes,
        &live(
            r#"
            const out = {}, mk = (tag, attrs, ...kids) => { const x = new El(tag, attrs); x.append(...kids); return x; };
            // 달력의 펼친 줄과 같은 모양을 넣어 본다
            const memo = mk("form", {class: "evmemo", "data-id": "60", "data-version": "4"}, mk("textarea", {name: "body"}), mk("p", {class: "said"}));
            const task = mk("form", {class: "evtask", "data-ev": "60"}, mk("input", {name: "title"}), mk("input", {name: "day", value: "2026-11-05"}));
            const box = mk("div", {class: "card evk"}, task, mk("p", {class: "said"}));
            document.querySelector("main").append(memo, box);
            let reply = c => [409, {error: "version_conflict", item: {id: 60, version: 5}}];
            answer(c => c.url === "/edit" ? reply(c) : c.url === "/here" ? [200, page] : [404, {}]);
            const n = posts().length;
            memo.querySelector("textarea").value = " 3층 회의실 ";
            out.kept = await submit(memo);
            out.clash = [said(memo), memo.querySelector("textarea").value, memo.dataset.version];
            reply = c => [200, {ok: true, item: {id: 60, version: 6}}];
            await submit(memo);
            out.memo = posts().slice(n);
            const m = posts().length;
            await submit(task);
            out.blank = posts().length - m;
            field(task, "title").value = " 자료 인쇄 ";
            reply = c => c.body.op === "add" ? [200, {ok: true, item: {id: 81}}] : [504, {}];
            await submit(task);
            out.said = said(box);
            reply = c => [200, {ok: true, link: 9}];
            await submit(task);
            out.task = posts().slice(m);
            return out;"#,
        ),
        Value::Null,
        json!({}),
    );
    assert_eq!(out["kept"], true);
    assert_eq!(out["clash"], json!([say("kept_text"), " 3층 회의실 ", "5"]));
    assert_eq!(
        out["memo"],
        json!([{"op": "iset", "id": 60, "version": 4, "body": "3층 회의실"}, {"op": "iset", "id": 60, "version": 5, "body": "3층 회의실"}])
    );
    assert_eq!(out["blank"], 0);
    assert_eq!(out["said"], say("api_timeout"));
    assert_rid(&pop(&mut out["task"][0], "request_id"));
    assert_eq!(
        out["task"],
        json!([{"op": "add", "title": "자료 인쇄", "day": "2026-11-05"}, {"op": "attach", "from": 81, "to": 60},
               {"op": "attach", "from": 81, "to": 60}])
    );
}

/// node 쪽(읽기 보기에서 본문 칸 열기)만. 나머지는 `board_editor.rs` 의 같은 이름 시험.
#[test]
fn editor_test_note_body_opens_from_the_reading_view_scene() {
    let body = "[링크](https://example.com) 본문";
    let routes =
        editor_routes().set("/item?id=42", with(&said(), json!({"project_id": null, "body": body, "body_parts": 1, "body_part": 1})));
    let out = scene_with(
        "/item/42",
        routes,
        &live(
            r#"
            const f = document.querySelector("form.iedit"), md = () => document.querySelector(".val"), out = {};
            const v = f.querySelector(".md"), x = fieldOf(f, "body");
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 42, version: 2}}] : [404, {}]);
            out.start = [v.getAttribute("role"), x.hidden, x.value];
            await click(v.querySelector("a"));
            out.link = x.hidden;
            fire("keydown", v, {key: "Enter"});
            out.key = x.hidden;
            x.value = "고친 본문";
            await leave(x);
            out.sent = posts();
            out.back = [x.hidden, f.querySelector(".md").hidden];
            return out;"#,
        ),
        Value::Null,
        json!({}),
    );
    assert_eq!(out["start"], json!(["button", true, body]));
    assert_eq!(out["link"], true);
    assert_eq!(out["key"], false);
    assert_eq!(out["sent"], json!([{"op": "iset", "id": 42, "version": 1, "body": "고친 본문"}]));
    assert_eq!(out["back"], json!([true, false]));
}

/// 본문 맨 앞 빈 줄은 칸에 그대로 열리고 저장에서도 남는다. 끝 공백은 떼고, 공백뿐인 본문은 빈 본문으로 보낸다.
#[test]
fn editor_test_note_body_keeps_leading_blank_lines_scene() {
    let routes = editor_routes()
        .set("/item?id=42", with(&said(), json!({"project_id": null, "body": "\n\n첫 글", "body_parts": 1, "body_part": 1})));
    let out = scene_with(
        "/item/42",
        routes,
        &live(
            r#"
            const f = document.querySelector("form.iedit"), x = fieldOf(f, "body"), out = {};
            let v = 2;
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 42, version: v++}}] : [404, {}]);
            out.start = x.value;
            fire("keydown", f.querySelector(".md"), {key: "Enter"});
            x.value = "\n\n첫 글 고침 ";
            await leave(x);
            out.after = x.value;
            fire("keydown", f.querySelector(".md"), {key: "Enter"});
            x.value = " \n ";
            await leave(x);
            out.sent = posts();
            return out;"#,
        ),
        Value::Null,
        json!({}),
    );
    assert_eq!(out["start"], "\n\n첫 글");
    assert_eq!(out["after"], "\n\n첫 글 고침");
    assert_eq!(
        out["sent"],
        json!([{"op": "iset", "id": 42, "version": 1, "body": "\n\n첫 글 고침"}, {"op": "iset", "id": 42, "version": 2, "body": ""}])
    );
}

/// `self.scene("/item/12", scenario, routes=self.task_page_routes())`.
fn task_scene(scenario: &str) -> Value {
    scene_with("/item/12", task_page_routes(json!({})), scenario, Value::Null, json!({}))
}

#[test]
fn editor_test_big_title_opens_the_title_cell() {
    let out = task_scene(&live(
        r##"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 12, version: 5}}] : [404, {}]);
            const f = () => document.querySelector("form.iedit"), h = () => document.querySelector("h1.ttl"), out = {};
            const row = () => f().querySelector("label.ttl");
            out.shut = [row().hidden, document.querySelectorAll("h1").length];
            await click(h());
            const x = fieldOf(f(), "title");
            out.open = [row().hidden, x.hidden, document.activeElement === x];
            x.value = "큰 제목에서 고침";
            fire("keydown", x, {key: "Enter"});
            await settle();
            out.saved = [h().textContent, row().hidden, x.hidden, cellOf(f(), "title").textContent, posts()];
            await click(h());
            const y = fieldOf(f(), "title");
            fire("keydown", y, {key: "Escape"});
            await settle();
            out.esc = [row().hidden, posts().length, document.activeElement === h()];
            return out;"##,
    ));
    assert_eq!(out["shut"], json!([true, 1]));
    assert_eq!(out["open"], json!([false, false, true]));
    assert_eq!(
        out["saved"],
        json!(["큰 제목에서 고침", true, true, "큰 제목에서 고침", [{"op": "set", "id": 12, "version": 4, "title": "큰 제목에서 고침"}]])
    );
    assert_eq!(out["esc"], json!([true, 1, true]));
}

#[test]
fn editor_test_task_page_saves_one_cell_at_a_time() {
    let out = task_scene(&live(
        r##"
            let reply = [200, {ok: true, item: {id: 12, version: 5}}];
            answer(c => c.url === "/edit" ? reply : [404, {}]);
            const f = () => document.querySelector("form.iedit"), out = {};
            out.shut = [fieldOf(f(), "title").hidden, cellOf(f(), "title").hidden, cellOf(f(), "title").textContent];
            const x = await openCell(f(), "title");
            out.open = [x.hidden, cellOf(f(), "title").hidden, document.activeElement === x];
            await leave(x);
            out.nothing = [posts().length, x.hidden, f().querySelector(".said").textContent];
            await edit(f(), "title", "API 붙이기 2차");
            out.saved = [cellOf(f(), "title").textContent, cellOf(f(), "title").hidden, document.querySelector("h1").textContent, f().dataset.version];
            out.toast = document.querySelector("#undo").textContent;
            await edit(f(), "tag_list", "회고, 지식");
            out.sent = posts();
            await click(document.querySelector("#undo").querySelector("button.undo"));
            out.undid = posts().at(-1);
            return out;"##,
    ));
    assert_eq!(out["shut"], json!([true, false, "API 붙이기"]));
    assert_eq!(out["open"], json!([false, true, true]));
    assert_eq!(out["nothing"], json!([0, true, ""]));
    assert_eq!(out["saved"], json!(["API 붙이기 2차", false, "API 붙이기 2차", "5"]));
    assert_eq!(out["toast"], "'API 붙이기 2차' 저장했어요. 되돌리기");
    assert_eq!(
        out["sent"],
        json!([{"op": "set", "id": 12, "version": 4, "title": "API 붙이기 2차"},
                                   {"op": "set", "id": 12, "version": 5, "tag_list": ["회고", "지식"]}])
    );
    assert_eq!(out["undid"], json!({"op": "set", "id": 12, "version": 5, "tag_list": ["급함"]}));
}

#[test]
fn editor_test_status_buttons_still_undo() {
    let out = task_scene(
        r##"
            let reply = [200, {ok: true, item: {id: 12, version: 5}}];
            answer(c => c.url === "/edit" ? reply : c.url === "/here" ? [200, page] : [404, {}]);
            const out = {};
            await click(document.querySelector('button[data-iop="done"]'));
            const toast = document.querySelector("#undo");
            out.toast = [toast.textContent, toast.hidden];
            await click(toast.querySelector("button.undo"));
            out.after = toast.hidden;
            await click(document.querySelector('button[data-iop="drop"]'));
            out.dropped = document.querySelector("#undo").textContent;
            reply = [409, {error: "version_conflict"}];
            await click(document.querySelector("#undo").querySelector("button.undo"));
            out.conflict = [document.querySelector("#undo").textContent, document.querySelector("#undo").hidden];
            timers.splice(0).forEach(t => t());
            out.expired = document.querySelector("#undo").hidden;
            return out;"##,
    );
    assert_eq!(out["toast"], json!(["'API 붙이기' 완료했어요. 되돌리기", false]));
    assert_eq!(out["after"], true);
    assert_eq!(out["dropped"], "'API 붙이기' 취소했어요. 되돌리기");
    assert_eq!(out["conflict"], json!([say("version_conflict"), false]));
    assert_eq!(out["expired"], true);
}

/// 봇이 먼저 바꾼 일에서 단추를 누르면 한 번은 거절되지만, 화면과 버전을 새로 받아 다음 누름은 된다.
#[test]
fn editor_test_status_button_works_after_conflict() {
    let out = task_scene(
        r##"
            const fresh = page.replaceAll('data-version="4"', 'data-version="7"').replaceAll("API 붙이기", "봇이 바꾼 제목");
            answer(c => c.url === "/edit" ? (c.body.version === 7 ? [200, {ok: true, item: {id: 12, version: 8}}]
                                             : [409, {error: "version_conflict", item: {id: 12, version: 7}}])
                       : c.url === "/here" ? [200, fresh] : [404, {}]);
            const out = {}, bar = () => document.querySelector(".iacts");
            await click(document.querySelector('button[data-iop="done"]'));
            out.first = [bar().querySelector(".said").textContent, bar().dataset.version, document.querySelector("h1").textContent];
            await click(document.querySelector('button[data-iop="done"]'));
            out.sent = calls.filter(c => c.url === "/edit").map(c => c.body.version);
            out.toast = document.querySelector("#undo").textContent;
            return out;"##,
    );
    assert_eq!(out["first"], json!([say("version_conflict"), "7", "봇이 바꾼 제목"]));
    assert_eq!(out["sent"], json!([4, 7]));
    assert_eq!(out["toast"], "'봇이 바꾼 제목' 완료했어요. 되돌리기");
}

#[test]
fn editor_test_cell_keys() {
    let out = task_scene(&live(
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 12, version: 5}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const f = document.querySelector("form.iedit"), out = {};
            let x = await openCell(f, "title");
            x.value = "버릴 글";
            await press(x, "Escape");
            out.esc = [x.value, x.hidden, posts().length, document.activeElement === document.querySelector("h1.ttl")];
            x = await openCell(f, "title");
            x.value = "엔터로 저장";
            const ev = fire("keydown", x, {key: "Enter"});
            await settle();
            out.enter = [ev.defaultPrevented, posts().length, x.hidden];
            const b = await openCell(f, "body");
            b.value = "둘째 줄까지";
            const line = fire("keydown", b, {key: "Enter"});
            out.newline = [line.defaultPrevented, b.hidden];
            fire("keydown", b, {key: "Enter", metaKey: true});
            await settle();
            out.cmd = [posts().length, b.hidden];
            const n = await openCell(f, "title");
            n.value = "한글 조합 중";
            const han = fire("keydown", n, {key: "Enter", isComposing: true});
            out.composing = [han.defaultPrevented, n.hidden];
            return out;"#,
    ));
    assert_eq!(out["esc"], json!(["API 붙이기", true, 0, true]));
    assert_eq!(out["enter"], json!([true, 1, true]));
    assert_eq!(out["newline"], json!([false, false]));
    assert_eq!(out["cmd"], json!([2, true]));
    assert_eq!(out["composing"], json!([false, false]));
}

#[test]
fn editor_test_cells_save_in_order() {
    let out = task_scene(&live(
        r#"
            let v = 4, gate = null;
            answer(async c => { if (c.url !== "/edit") return c.url === "/here" ? [200, page] : [404, {}];
                                if (c.body.version !== v) return [409, {error: "version_conflict"}];
                                if (c.body.title) await new Promise(r => { gate = r; });
                                v += 1; return [200, {ok: true, item: {id: 12, version: v}}]; });
            const f = document.querySelector("form.iedit");
            const a = await openCell(f, "title"); a.value = "먼저"; a.blur(); fire("focusout", a, {relatedTarget: null});
            const b = await openCell(f, "tag_list"); b.value = "둘째"; b.blur(); fire("focusout", b, {relatedTarget: null});
            await settle();
            const waiting = posts().length;
            gate();
            await settle();
            return {waiting, sent: posts().map(p => [p.version, Object.keys(p).at(-1)]), version: f.dataset.version};"#,
    ));
    assert_eq!(out, json!({"waiting": 1, "sent": [[4, "title"], [5, "tag_list"]], "version": "6"}));
}

#[test]
fn editor_test_bot_changed_another_cell() {
    let out = task_scene(&live(
        r#"
            let n = 0;
            answer(c => { if (c.url !== "/edit") return [404, {}];
                          return ++n === 1 ? [409, {error: "version_conflict", item: {id: 12, version: 7, title: "API 붙이기", tags: ["봇"], day: null, body: ""}}]
                                           : [200, {ok: true, item: {id: 12, version: 8}}]; });
            const f = document.querySelector("form.iedit");
            await edit(f, "title", "내 제목");
            return {sent: posts().map(p => p.version), said: f.querySelector(".said").textContent, shown: cellOf(f, "title").textContent, version: f.dataset.version};"#,
    ));
    assert_eq!(out, json!({"sent": [4, 7], "said": "", "shown": "내 제목", "version": "8"}));
}

#[test]
fn editor_test_bot_changed_the_same_cell() {
    let out = task_scene(&live(
        r#"
            let reply = [409, {error: "version_conflict", item: {id: 12, version: 7, title: "봇 제목", tags: [], day: null, body: ""}}];
            answer(c => c.url === "/edit" ? reply : [404, {}]);
            const f = document.querySelector("form.iedit"), out = {};
            await edit(f, "title", "내 제목");
            const x = fieldOf(f, "title");
            out.held = [x.value, x.hidden, f.querySelector(".said").textContent, f.querySelector(".clash").textContent, posts().length];
            await leave(x);
            out.again = posts().length;
            reply = [200, {ok: true, item: {id: 12, version: 8}}];
            fire("keydown", x, {key: "Enter"});
            await settle();
            out.saved = [posts().at(-1).version, x.hidden, cellOf(f, "title").textContent];
            return out;"#,
    ));
    assert_eq!(out["held"], json!(["내 제목", false, say("kept_text"), "지금 저장된 값: 제목 '봇 제목'", 1]));
    assert_eq!(out["again"], 1);
    assert_eq!(out["saved"], json!([7, true, "내 제목"]));
}

#[test]
fn editor_test_body_grew_too_long_while_typing() {
    let out = task_scene(&live(
        r#"
            answer(c => c.url === "/edit" ? [409, {error: "version_conflict", item: {id: 12, version: 7, title: "API 붙이기", tags: [], day: null, body: null}}]
                                          : c.url === "/here" ? [200, page] : [404, {}]);
            const f = document.querySelector("form.iedit");
            await edit(f, "body", "칸이 없어질 글");
            const x = fieldOf(f, "body");
            fire("keydown", x, {key: "Enter", metaKey: true});
            await settle();
            return {sent: posts().length, kept: [x.value, x.hidden, x.readOnly], said: f.querySelector(".said").textContent};"#,
    ));
    assert_eq!(out, json!({"sent": 1, "kept": ["칸이 없어질 글", false, true], "said": say("long_body")}));
}

#[test]
fn editor_test_failed_save_keeps_the_text() {
    let out = task_scene(&live(
        r#"
            let reply = [504, {}];
            answer(c => c.url === "/edit" ? reply : c.url === "/here" ? [200, page] : [404, {}]);
            const f = document.querySelector("form.iedit"), key = k => f.querySelectorAll("button").find(b => b.dataset.cell === k);
            await edit(f, "title", "못 간 글");
            const x = fieldOf(f, "title"), out = {kept: [x.value, x.hidden, f.querySelector(".said").textContent, x.readOnly]};
            await leave(x);
            out.still = posts().length;
            reply = [200, {ok: true, item: {id: 12, version: 5}}];
            await click(key("again"));
            out.retry = [posts().length, x.hidden, f.querySelector(".fixes")];
            return out;"#,
    ));
    assert_eq!(out["kept"], json!(["못 간 글", false, say("api_timeout"), false]));
    assert_eq!(out["still"], 1);
    assert_eq!(out["retry"], json!([2, true, null]));
}

#[test]
fn editor_test_phone_can_drop_a_stuck_cell() {
    let out = task_scene(&live(
        r#"
            answer(c => c.url === "/edit" ? [504, {}] : c.url === "/here" ? [200, page] : [404, {}]);
            const f = document.querySelector("form.iedit");
            await edit(f, "title", "버릴 글");
            await click(f.querySelectorAll("button").find(b => b.dataset.cell === "back"));
            const x = fieldOf(f, "title");
            return [x.value, x.hidden, f.querySelector(".said").textContent, posts().length];"#,
    ));
    assert_eq!(out, json!(["API 붙이기", true, "", 1]));
}

#[test]
fn editor_test_typing_waits_for_the_answer() {
    let out = task_scene(&live(
        r#"
            let gate;
            answer(c => c.url === "/edit" ? new Promise(r => { gate = () => r([200, {ok: true, item: {id: 12, version: 5}}]); }) : c.url === "/here" ? [200, page] : [404, {}]);
            const f = document.querySelector("form.iedit"), x = await openCell(f, "title");
            x.value = "보낸 글";
            fire("keydown", x, {key: "Enter"});
            await settle();
            const out = {locked: x.readOnly};
            fire("keydown", x, {key: "Escape"});
            out.esc = [x.value, x.hidden];
            gate();
            await settle();
            out.done = [x.readOnly, cellOf(f, "title").textContent];
            return out;"#,
    ));
    assert_eq!(out, json!({"locked": true, "esc": ["보낸 글", false], "done": [false, "보낸 글"]}));
}

/// 사람, 장소(088)가 있는 길. 할 일 추가 칸의 data-who 로 간다.
fn who_routes() -> Routes {
    editor_routes()
        .set("/projects?subkind=person", json!([sub(20, "김원장", "person")]))
        .set("/projects?subkind=place", json!([sub(21, "A치과 회의실", "place")]))
}

#[test]
fn editor_test_at_picks_people_and_keeps_the_name() {
    let out = scene_with(
        "/tasks",
        who_routes(),
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 1, project: null}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const form = document.querySelector("form.add"), i = field(form, "title"), out = {};
            const hints = () => form.querySelectorAll("button.sug").map(b => [b.textContent, b.dataset.word ?? null]);
            await type(i, "전화 @김"); out.some = hints();
            await click(form.querySelector("button.sug"));
            out.value = i.value;
            await type(i, "@김원장에게 전화 @A치과 회의실 @아버지");
            out.seen = form.querySelector(".parse").textContent;
            await submit(form);
            out.posts = calls.filter(c => c.url === "/edit").map(c => { const {request_id, ...b} = c.body; return b; });
            return out;"#,
        Value::Null,
        json!({}),
    );
    assert_eq!(out["some"], json!([["@김원장", "사람"], ["새 사람으로 추가", null], ["새 장소로 추가", null]]), "후보에 종류가 붙는다");
    assert_eq!(out["value"], "전화 @김원장", "사람을 고르면 띄어쓰기 없이 이름 바로 뒤에 커서가 온다");
    assert_eq!(out["seen"], "Enter로 추가 '김원장에게 전화 A치과 회의실' | 10/27(화) | @아버지 | @김원장 | @A치과 회의실");
    assert_eq!(
        out["posts"],
        json!([{"op": "add", "title": "김원장에게 전화 A치과 회의실", "day": "2026-10-27", "areas": ["아버지"],
                "with": ["김원장", "A치과 회의실"], "text": "@김원장에게 전화 @A치과 회의실 @아버지"}]),
        "조사가 붙어도 사람으로 알고, 제목에는 @ 만 뗀 이름이 남는다"
    );
}

#[test]
fn editor_test_at_makes_a_new_person() {
    let out = scene_with(
        "/tasks",
        who_routes(),
        r#"
            answer(c => c.url === "/edit" && c.body.op === "pnew" ? [200, {ok: true, item: {id: 30}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const form = document.querySelector("form.add"), i = field(form, "title"), out = {};
            const hints = () => form.querySelectorAll("button.sug").map(b => b.textContent);
            await type(i, "@김원"); out.near = hints();
            await type(i, "연락 @박실장");
            await click(form.querySelector("button.sug.new"));
            out.posts = calls.filter(c => c.url === "/edit").map(c => { const {request_id, ...b} = c.body; return b; });
            out.value = i.value;
            out.seen = form.querySelector(".parse").textContent;
            await type(i, "@박"); out.now = hints();
            return out;"#,
        Value::Null,
        json!({}),
    );
    assert_eq!(out["near"], json!(["@김원장", "새 사람으로 추가", "새 장소로 추가"]));
    assert_eq!(out["posts"], json!([{"op": "pnew", "pname": "박실장", "subkind": "person"}]));
    assert_eq!(out["value"], "연락 @박실장");
    assert_eq!(out["seen"], "Enter로 추가 '연락 박실장' | 10/27(화) | @박실장");
    assert_eq!(out["now"], json!(["@박실장", "새 사람으로 추가", "새 장소로 추가"]), "만든 사람은 바로 후보에 든다");
}

#[test]
fn editor_test_row_editor_shows_people() {
    let task = with(&edit_task(), json!({"with": [{"id": 20, "name": "김원장", "subkind": "person", "link_id": 41}]}));
    let out = scene(
        "/tasks",
        r#"
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects, areas: [], made: ""}]
                      : c.url === "/edit" && c.body.op === "with" ? [200, {ok: true, link: 42}]
                      : c.url === "/edit" ? [200, {ok: true}] : c.url === "/here" ? [200, page] : [404, {}]);
            await click(row(12));
            const box = editor().querySelector(".areas"), b = box.querySelector("button.area"), out = {};
            out.shown = [box.hidden, b.textContent, b.getAttribute("aria-pressed")];
            await click(b); await click(b);
            out.posts = calls.filter(c => c.url === "/edit").map(c => c.body);
            return out;"#,
        json!({"task": task, "projects": edit_projects()}),
    );
    assert_eq!(out["shown"], json!([false, "김원장", "true"]));
    assert_eq!(out["posts"], json!([{"op": "unlink", "link": 41}, {"op": "with", "from": 12, "to": 20}]), "떼고 다시 잇는다");
}

/// 일정 추가 칸도 @ 로 사람, 장소를 잇는다. 이름 목록은 칸에 처음 들어올 때 /canvas.json?who=1 에서 받는다.
#[test]
fn editor_test_event_box_reads_people() {
    let mut out = scene(
        &at_page(),
        r#"
            answer(c => c.url === "/canvas.json?who=1" ? [200, {who: [[20, "김원장", "person"], [21, "A치과", "place"]]}]
                      : c.url === "/edit" ? [200, {ok: true, item: {id: 94}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const f = () => document.querySelector("form.evadd"), box = () => f().querySelector("input"), out = {};
            fire("focusin", box()); await settle();
            await type(box(), "내일 오후 3시 @김");
            out.some = f().querySelectorAll("button.sug").map(b => [b.textContent, b.dataset.word ?? null]);
            await type(box(), "내일 오후 3시 @김원장과 미팅 @A치과");
            out.seen = f().querySelector(".parse").textContent;
            await submit(f());
            out.sent = calls.filter(c => c.url === "/edit").at(-1).body;
            return out;"#,
        json!({}),
    );
    assert_eq!(out["some"], json!([["@김원장", "사람"], ["새 사람으로 추가", null], ["새 장소로 추가", null]]));
    assert_eq!(out["seen"], "Enter로 추가 '김원장과 미팅 A치과' | 10/30(금) 15:00 | @김원장 | @A치과");
    assert_rid(&pop(&mut out["sent"], "request_id"));
    assert_eq!(
        out["sent"],
        json!({"op": "event", "title": "김원장과 미팅 A치과", "day": "2026-10-30", "starts_at": "15:00",
               "with": ["김원장", "A치과"], "text": "내일 오후 3시 @김원장과 미팅 @A치과"})
    );
}

/// 일정 추가 칸과 빠른 메모 칸도 할 일 칸처럼 @영역 을 알아듣는다. 영역 목록은 칸에 처음 들어올 때 /canvas.json?who=1 에서 받는다.
/// 모르는 @이름은 제목에 그대로 남는다.
#[test]
fn editor_test_event_and_note_boxes_read_areas() {
    let mut out = scene(
        &at_page(),
        r#"
            answer(c => c.url === "/canvas.json?who=1" ? [200, {who: [[20, "김원장", "person"], [30, "개인 건강", "area"]]}]
                      : c.url === "/edit" ? [200, {ok: true, item: {id: 94}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const f = () => document.querySelector("form.evadd"), box = () => f().querySelector("input"), out = {};
            fire("focusin", box()); await settle();
            await type(box(), "내일 오후 3시 @개인");
            out.some = f().querySelectorAll("button.sug").map(b => [b.textContent, b.dataset.word ?? null]);
            await type(box(), "내일 오후 3시 검진 @개인 건강 @김원장 @모름");
            out.seen = f().querySelector(".parse").textContent;
            await submit(f());
            out.sent = calls.filter(c => c.url === "/edit").at(-1).body;
            const n = () => document.querySelector("form.note.quick"), nbox = () => n().querySelector("input");
            fire("focusin", nbox()); await settle();
            await type(nbox(), "@개인 건강 떠오른 생각");
            out.nseen = n().querySelector(".parse").textContent;
            await submit(n());
            out.nsent = calls.filter(c => c.url === "/edit").at(-1).body;
            out.nsaid = n().querySelector(".parse").textContent;
            fire("focusin", nbox()); await settle();
            await type(nbox(), "@개인 건강");
            out.nempty = n().querySelector(".parse").textContent;
            await type(nbox(), "그냥 메모 @모름");
            out.nplain = n().querySelector(".parse").textContent;
            return out;"#,
        json!({}),
    );
    assert_eq!(out["some"], json!([["@개인 건강", "영역"], ["새 사람으로 추가", null], ["새 장소로 추가", null]]));
    assert_eq!(out["seen"], "Enter로 추가 '검진 김원장 @모름' | 10/30(금) 15:00 | @개인 건강 | @김원장");
    assert_rid(&pop(&mut out["sent"], "request_id"));
    assert_eq!(
        out["sent"],
        json!({"op": "event", "title": "검진 김원장 @모름", "day": "2026-10-30", "starts_at": "15:00",
               "areas": ["개인 건강"], "with": ["김원장"], "text": "내일 오후 3시 검진 @개인 건강 @김원장 @모름"})
    );
    assert_eq!(out["nseen"], "Enter로 추가 '떠오른 생각' | @개인 건강");
    assert_rid(&pop(&mut out["nsent"], "request_id"));
    assert_eq!(out["nsent"], json!({"op": "note", "log": "떠오른 생각", "tags": ["메모"], "areas": ["개인 건강"]}));
    assert_eq!(out["nsaid"], "남겼어요. '떠오른 생각' | @개인 건강");
    assert_eq!(out["nempty"], "@영역 말고 메모 내용도 입력해 주세요.");
    assert_eq!(out["nplain"], "", "영역이 없으면 미리보기를 내지 않는다");
}
