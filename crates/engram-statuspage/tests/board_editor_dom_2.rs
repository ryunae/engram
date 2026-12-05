//! 보드 편집기(`Editor`)의 화면 스크립트를 가짜 DOM 하네스(`common/editor_dom.js`)로 돌리는 시험의 뒤쪽 절반이다
//! (`editor_test_late_answer_leaves_the_next_cell_alone` 부터). 앞쪽은 `board_editor_dom.rs`.
//! 하네스는 Chrome 빈 탭에서 돈다(`common/editor_dom.rs`). 화면 HTML 은 Rust 화면이 그린다.
//!
//! 하네스와 상관없는 확인이 섞인 시험은 그 확인을 `board_editor.rs` 에 두고, 하네스 쪽만 같은 이름 뒤에 `_scene` 을 붙여 여기 둔다.

mod common;

use common::board::*;
use common::board3::*;
use common::editor_dom::*;
use common::{with, without};
use engram_testkit::{Value, json};

const DAILY_PATH: &str = "/daily?day=2026-10-29";
const R_DAY: &str = "/routines?from=2026-10-29&to=2026-10-29";

fn at_page() -> String {
    format!("/?at={AT}")
}

/// `self.scene("/item/12", scenario, routes=self.task_page_routes())`.
fn task_scene(scenario: &str) -> Value {
    scene_with("/item/12", task_page_routes(json!({})), scenario, Value::Null, json!({}))
}

/// `task=EDIT_TASK, projects=EDIT_PROJECTS`.
fn editing() -> Value {
    json!({"task": edit_task(), "projects": edit_projects()})
}

/// `{**self.routes(), DAY_PATH: BULK_DAY}`.
fn bulk_routes() -> Routes {
    editor_routes().set(DAY_PATH, bulk_day())
}

/// 그 글이 `request_id` 를 빼고 같다(`{k: v for k, v in b.items() if k != "request_id"}`).
fn bare(v: &Value) -> Value {
    without(v, "request_id")
}

fn weather_fields() -> Value {
    json!([{"name": "오전", "label": "오전"}, {"name": "오후", "label": "오후"}, {"name": "밤", "label": "늦은 밤"}])
}

/// `weather(id=50, **props)`.
fn weather(props: Value) -> Value {
    json!({"id": 50, "type": "날씨", "title": format!("날씨 {AT}"), "day": AT, "version": 2, "fields": weather_fields(), "props": props})
}

/// `daily_routes(*daily)`.
fn daily_routes(daily: &[Value]) -> Routes {
    let mut notes: Vec<Value> =
        daily.iter().map(|n| pnote(n["id"].as_i64().unwrap(), n["title"].as_str().unwrap(), json!([n["type"]]), AT)).collect();
    notes.extend(p29()["notes"].as_array().unwrap().iter().cloned());
    let total = notes.len();
    board().set(DAY_PATH, with(&p29(), json!({"notes": notes, "notes_total": total}))).set(DAILY_PATH, json!(daily))
}

/// `DAY_ROUTINES`.
fn day_routines() -> Value {
    routines(
        AT,
        AT,
        vec![
            routine("r1", "피아노", json!(["free"]), "active"),
            routine("r2", "산책", json!(["due"]), "active"),
            routine("r3", "줄넘기", json!(["none"]), "paused"),
        ],
    )
}

/// `setting(key, label, days, since, state="active")`.
fn setting(key: &str, label: &str, days: Value, since: &str, state: &str) -> Value {
    json!({"key": key, "label": label, "days": days, "state": state, "since": since, "cells": ["none"]})
}

/// `SETTINGS`.
fn settings() -> Value {
    json!({"today": AT, "from": AT, "to": AT, "version": 7,
           "routines": [setting("r1", "피아노", json!([1, 5]), "2026-10-15", "active"), setting("r2", "산책", json!([1, 2, 3, 4, 5, 6, 7]), "2026-09-14", "active"),
                        setting("r3", "줄넘기", json!([]), "2026-10-22", "paused"), setting("r4", "걷기", json!([]), "2026-10-20", "ended")]})
}

#[test]
fn editor_test_late_answer_leaves_the_next_cell_alone() {
    let out = task_scene(&live(
        r#"
            let gate;
            answer(c => c.url === "/edit" ? new Promise(r => { gate = () => r([200, {ok: true, item: {id: 12, version: 5}}]); }) : c.url === "/here" ? [200, page] : [404, {}]);
            const f = document.querySelector("form.iedit"), x = await openCell(f, "title");
            x.value = "먼저 보낸 글";
            fire("keydown", x, {key: "Enter"});
            await settle();
            const y = await openCell(f, "tag_list");
            gate();
            await settle();
            return [document.activeElement === y, y.hidden, posts().length];"#,
    ));
    assert_eq!(out, json!([true, false, 1]));
}

#[test]
fn editor_test_saving_keeps_the_status_buttons_current() {
    let out = task_scene(&live(
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 12, version: 5}}] : [500, {}]);
            const f = document.querySelector("form.iedit");
            await edit(f, "title", "새 제목");
            await click(document.querySelector('button[data-iop="done"]'));
            return posts().at(-1);"#,
    ));
    assert_eq!(out, json!({"op": "done", "id": 12, "version": 5}));
}

#[test]
fn editor_test_half_typed_date_is_not_saved() {
    let out = task_scene(&live(
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 12, version: 5}}] : [404, {}]);
            const f = document.querySelector("form.iedit"), x = await openCell(f, "day");
            x.value = ""; x.validity = {badInput: true};
            await leave(x);
            return [posts().length, x.closest(".dayf").hidden, f.querySelector(".said").textContent];"#,
    ));
    assert_eq!(out, json!([0, false, say("bad_day")]));
}

#[test]
fn editor_test_spaces_alone_change_nothing() {
    let out = task_scene(&live(
        r#"
            const f = document.querySelector("form.iedit"), x = await openCell(f, "title");
            x.value = x.value + "  ";
            await leave(x);
            return [posts().length, x.value, x.hidden];"#,
    ));
    assert_eq!(out, json!([0, "API 붙이기", true]));
}

#[test]
fn editor_test_window_blur_keeps_the_cell_open() {
    let out = task_scene(&live(
        r#"
            const f = document.querySelector("form.iedit"), x = await openCell(f, "title");
            x.value = "쓰던 글";
            fire("focusout", x, {relatedTarget: null});
            await settle();
            return [posts().length, x.hidden];"#,
    ));
    assert_eq!(out, json!([0, false]));
}

#[test]
fn editor_test_selecting_note_text_does_not_open_the_cell() {
    let routes =
        editor_routes().set("/item?id=42", with(&said(), json!({"project_id": null, "body": "읽을 글", "body_parts": 1, "body_part": 1})));
    let out = scene_with(
        "/item/42",
        routes,
        &live(
            r#"
            getSelection = () => "읽을";
            const f = document.querySelector("form.iedit");
            await click(f.querySelector(".md"));
            return fieldOf(f, "body").hidden;"#,
        ),
        Value::Null,
        json!({}),
    );
    assert_eq!(out, true);
}

#[test]
fn editor_test_event_time_order_says_what_to_do() {
    let event = with(
        &item(60, "미팅", json!({"kind": "event", "status": "active", "day": AT})),
        json!({"starts_at": "10:00:00", "ends_at": "11:00:00", "project_id": null, "body_parts": 1, "body_part": 1}),
    );
    let routes = editor_routes().set("/item?id=60", event).set("/links?id=60", no_links());
    let out = scene_with(
        "/item/60",
        routes,
        &live(
            r#"
            answer(c => c.url === "/edit" ? [400, {error: "bad_request", field: "ends"}] : [404, {}]);
            const f = document.querySelector("form.iedit");
            await edit(f, "starts", "14:00");
            return [f.querySelector(".said").textContent, fieldOf(f, "starts").value];"#,
        ),
        Value::Null,
        json!({}),
    );
    assert_eq!(out, json!([say("bad_time"), "14:00"]));
}

#[test]
fn editor_test_conflict_with_a_project_off_the_list() {
    let out = task_scene(&live(
        r#"
            answer(c => c.url === "/edit" ? [409, {error: "version_conflict", item: {id: 12, version: 7, project_id: 999, project: "숨은 프로젝트", title: "API 붙이기", tags: [], day: null, body: ""}}]
                                          : c.url === "/here" ? [200, page] : [404, {}]);
            const f = document.querySelector("form.iedit"), x = await openCell(f, "project_id");
            x.value = "";
            fire("change", x);
            await settle();
            return [f.querySelector(".clash").textContent, x.querySelectorAll("option").at(-1).textContent];"#,
    ));
    assert_eq!(out, json!(["지금 저장된 값: 프로젝트 '숨은 프로젝트'", "숨은 프로젝트"]));
}

#[test]
fn editor_test_view_only_device_cannot_open_a_cell() {
    let scenario = &live(
        r#"
            const f = document.querySelector("form.iedit");
            await settle();
            await click(cellOf(f, "title"));
            return [fieldOf(f, "title").hidden, f.querySelector(".said").textContent];"#,
    );
    let run = |boot: u16| scene_with("/item/12", task_page_routes(json!({})), scenario, json!(boot), json!({}));
    assert_eq!(run(403), json!([true, say("view_only")]));
    assert_eq!(run(503), json!([true, say("view_only")]));
    assert_eq!(run(200), json!([false, ""]));
}

#[test]
fn editor_test_tick_and_editor_offer_undo() {
    let out = scene(
        &at_page(),
        r##"
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? [200, {ok: true, item: {id: 5, version: 9}}]
                        : c.url === "/here" ? [200, page] : [404, {}]);
            const posts = () => calls.filter(c => c.url === "/edit").map(c => c.body), toast = () => document.querySelector("#undo"), out = {};
            out.title = row(5).children[1].textContent;
            await click(row(5).querySelector("button.tick"));
            out.tick = toast().textContent;
            fire("keydown", document.querySelector("form.add").querySelector("input"), {key: "z", metaKey: true});
            await settle();
            out.typing = posts().length;
            const k = fire("keydown", row(4), {key: "z", metaKey: true});
            await settle();
            out.cmdz = [k.defaultPrevented, posts().at(-1), toast().hidden];
            await click(row(4).children[1]);
            await click(editor().querySelector('button[data-op="drop"]'));
            out.drop = toast().textContent;
            return out;"##,
        editing(),
    );
    assert_eq!(out["tick"], format!("'{}' 완료했어요. 되돌리기", out["title"].as_str().unwrap()));
    assert_eq!(out["typing"], 1);
    assert_eq!(out["cmdz"], json!([true, {"op": "reopen", "id": 5, "version": 9}, true]));
    assert_eq!(out["drop"], "'API 붙이기' 취소했어요. 되돌리기");
}

/// node 쪽(날짜 칸 비우기 단추를 눌러 보내기)만. 나머지는 `board_editor.rs` 의 같은 이름 시험.
#[test]
fn editor_test_date_fields_clear_and_phone_form_scene() {
    let out = task_scene(&live(
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 12, version: 5}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const f = document.querySelector("form.iedit");
            await click(cellOf(f, "day"));
            await click(f.querySelector("button.clear"));
            return [fieldOf(f, "day").value, posts()];"#,
    ));
    assert_eq!(out, json!(["", [{"op": "set", "id": 12, "version": 4, "day": null}]]));
}

/// node 쪽(보내는 동안 aria-busy)만. 나머지는 `board_editor.rs` 의 같은 이름 시험.
#[test]
fn editor_test_busy_forms_and_phone_rules_scene() {
    // 보내는 동안 그 칸에 aria-busy="true"(0.25초 넘으면 흐려짐), 끝나면 "false"
    let out = scene(
        "/notes",
        r#"
            let during = null;
            answer(c => { if (c.url === "/edit") { during = document.querySelector("form.note").getAttribute("aria-busy"); return [200, {ok: true, item: {id: 9}}]; }
                          return c.url === "/here" ? [200, page] : [404, {}]; });
            const f = document.querySelector("form.note");
            f.querySelector("textarea").value = "새 노트";
            await submit(f);
            return [during, document.querySelector("form.note").getAttribute("aria-busy")];"#,
        json!({}),
    );
    assert_eq!(out[0], "true");
    assert!(out[1].is_null() || out[1] == "false", "{}", out[1]); // 다시 받은 칸은 새 칸이라 표시가 없다
}

/// node 쪽(이 프로젝트로 할 일 더하기)만. 나머지는 `board_editor.rs` 의 같은 이름 시험.
#[test]
fn editor_test_project_page_adds_to_itself_scene() {
    let out = scene(
        "/project/2",
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 99, project: "가계 부"}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const form = () => document.querySelector("form.add"), out = {};
            await type(form().querySelector("input"), "영수증 정리 내일");
            out.look = form().querySelector(".parse").textContent;
            await submit(form());
            await type(form().querySelector("input"), "옮길 일 +engram");
            await submit(form());
            await type(form().querySelector("input"), "인박스로 +인박스");
            await submit(form());
            out.sent = calls.filter(c => c.url === "/edit").map(c => { const {request_id, ...b} = c.body; return b; });
            return out;"#,
        json!({}),
    );
    let look = out["look"].as_str().unwrap();
    assert!(look.ends_with(" | +가계 부"), "{look}");
    assert_eq!(
        out["sent"],
        json!([{"op": "add", "title": "영수증 정리", "day": out["sent"][0]["day"], "project_id": 2, "text": "영수증 정리 내일"},
                                   {"op": "add", "title": "옮길 일", "project": "engram", "text": "옮길 일 +engram"},
                                   {"op": "add", "title": "인박스로", "project_id": null, "text": "인박스로 +인박스"}])
    );
}

#[test]
fn editor_test_add_box_candidates_are_buttons() {
    let reels = "리본스튜디오 프로토타입 테스트";
    let out = scene(
        "/inbox",
        r#"
            let reply = [409, {error: "unknown_project", candidates: [{id: 3, name: reels}, {id: 4, name: "리본 편집"}]}];
            answer(c => c.url === "/edit" ? reply : c.url === "/here" ? [200, page] : [404, {}]);
            const form = () => document.querySelector("form.add"), posts = () => calls.filter(c => c.url === "/edit"), out = {};
            await type(form().querySelector("input"), `+${reels} 수업 추가 오류`);
            await submit(form());
            const said = form().querySelector(".said");
            out.said = said.textContent;
            out.buttons = [...said.querySelectorAll("button.cand")].map(x => [x.getAttribute("type"), x.dataset.name, x.textContent]);
            reply = [200, {ok: true, item: {id: 99, project: reels}}];
            await click(said.querySelectorAll("button.cand")[0]);
            out.spaced = posts().at(-1).body;
            reply = [409, {error: "unknown_project", candidates: [{id: 4, name: "리본 편집"}]}];
            await type(form().querySelector("input"), "+리본 컷 정리");
            await submit(form());
            reply = [200, {ok: true, item: {id: 100, project: "리본 편집"}}];
            await click(form().querySelector("button.cand"));
            out.partial = posts().at(-1).body;
            out.after = [form().querySelector("input").value, form().querySelector(".said").textContent];
            return out;"#,
        json!({"reels": reels}),
    );
    assert_eq!(out["said"], format!("'리본스튜디오' {} {reels} 리본 편집", say("pick_project")));
    assert_eq!(out["buttons"], json!([["button", reels, reels], ["button", "리본 편집", "리본 편집"]]));
    assert_eq!(
        bare(&out["spaced"]),
        json!({"op": "add", "title": "수업 추가 오류", "project": reels, "text": format!("+{reels} 수업 추가 오류")})
    );
    assert_eq!(bare(&out["partial"]), json!({"op": "add", "title": "컷 정리", "project": "리본 편집", "text": "+리본 컷 정리"}));
    assert_eq!(out["after"], json!(["", ""]));
}

#[test]
fn editor_test_bulk_moves_picked_rows_one_by_one() {
    let tasks = json!({"31": {"id": 31, "version": 5, "day": "2026-10-28", "status": "todo"},
                       "36": {"id": 36, "version": 2, "day": "2026-10-24", "status": "todo"},
                       "32": {"id": 32, "version": 3, "day": "2026-10-25", "status": "done"},
                       "34": {"id": 34, "version": 7, "day": "2026-10-30", "status": "todo"}});
    let out = scene_with(
        &at_page(),
        bulk_routes(),
        r#"
            const out = {};
            answer(c => {
                if (c.url === "/here") return [200, page];
                if (c.url.startsWith("/edit?id=")) return [200, {task: tasks[c.url.split("=")[1]], projects: []}];
                if (c.url === "/edit") return c.body.id === 36 ? [409, {error: "version_conflict", item: {}}]
                                                              : [200, {ok: true, item: {id: c.body.id, version: 9}}];
                return [404, {}];
            });
            const card = document.querySelector(".card.task"), go = card.querySelector("button.pick");
            await click(go);
            out.picking = [card.classList.contains("picking"), go.textContent, go.getAttribute("aria-pressed")];
            out.all = card.querySelectorAll("li.sel").map(li => li.dataset.id);
            out.tick = [row(31).querySelector("button.tick").getAttribute("aria-label"), row(31).querySelector("button.tick").getAttribute("aria-pressed")];
            await click(row(33).querySelector("button.tick"));
            await click(row(35));
            out.left = card.querySelectorAll("li.sel").map(li => li.dataset.id);
            out.noEditor = editor() === null;
            out.quiet = calls.length;
            await click(card.querySelector('button[data-to="2026-10-30"]'));
            out.calls = calls.map(c => [c.method, c.url, c.body ?? null]);
            out.said = document.querySelector(".card.task").querySelector(".said").textContent;
            return out;"#,
        Value::Null,
        json!({"tasks": tasks}),
    );
    assert_eq!(out["picking"], json!([true, "선택 끝내기", "true"]));
    assert_eq!(out["all"], json!(["31", "36", "32", "33", "34"]));
    assert_eq!(out["tick"], json!(["선택", "true"]));
    assert_eq!(out["left"], json!(["31", "36", "32", "34"]));
    assert_eq!(out["noEditor"], true);
    assert_eq!(out["quiet"], 0);
    assert_eq!(
        out["calls"],
        json!([["GET", "/edit?id=31", null], ["POST", "/edit", {"op": "set", "id": 31, "version": 5, "day": "2026-10-30"}],
                                    ["GET", "/edit?id=36", null], ["POST", "/edit", {"op": "set", "id": 36, "version": 2, "day": "2026-10-30"}],
                                    ["GET", "/edit?id=32", null],
                                    ["GET", "/edit?id=34", null], ["GET", "/here", null]])
    );
    assert_eq!(out["said"], "2개를 내일(10/30)로 옮겼어요. 2개는 다른 곳에서 먼저 바뀌어 그대로 뒀어요.");
}

#[test]
fn editor_test_bulk_drop_undate_none_picked_and_view_only() {
    let out = scene_with(
        &at_page(),
        bulk_routes(),
        r#"
            const out = {}, card = () => document.querySelector(".card.task");
            let gets = 0;
            answer(c => c.url === "/here" ? [200, page] : c.url.startsWith("/edit?id=") ? (gets++ ? [403, {error: "view_only"}]
                        : [200, {task: {id: 31, version: 5, day: "2026-10-28", status: "todo"}, projects: []}])
                        : c.url === "/edit" ? [200, {ok: true, item: {}}] : [404, {}]);
            await click(card().querySelector("button.pick"));
            for (const li of card().querySelectorAll("li.sel")) await click(li);
            await click(card().querySelector('button[data-to="drop"]'));
            out.none = [card().querySelector(".said").textContent, calls.length];
            await click(row(31)); await click(row(36));
            await click(card().querySelector('button[data-to=""]'));
            out.calls = calls.map(c => [c.method, c.url, c.body ?? null]);
            out.said = card().querySelector(".said").textContent;
            out.after = card().classList.contains("picking");
            await click(card().querySelector("button.pick")); await press(row(31), "Escape");
            return out;"#,
        Value::Null,
        json!({}),
    );
    assert_eq!(out["none"], json!([say("none_picked"), 0]));
    assert_eq!(
        out["calls"],
        json!([["GET", "/edit?id=31", null], ["POST", "/edit", {"op": "set", "id": 31, "version": 5, "day": null}],
                                    ["GET", "/edit?id=36", null], ["GET", "/here", null]])
    );
    assert_eq!(out["said"], "1개를 날짜 없음으로 바꿨어요. 이 기기에서는 보기만 돼요.");
    assert_eq!(out["after"], false);
}

#[test]
fn editor_test_refresh_waits_while_picking() {
    let out = scene_with(
        &at_page(),
        bulk_routes(),
        r#"
            const gets = () => calls.filter(c => c.url === "/here").length;
            answer(c => c.url === "/here" ? [200, page] : [404, {}]);
            await click(document.querySelector(".card.task").querySelector("button.pick"));
            later(65000); await tick();
            const held = gets();
            await click(document.querySelector(".card.task").querySelector("button.pick"));
            return [held, gets(), document.querySelector(".card.task").classList.contains("picking")];"#,
        Value::Null,
        json!({}),
    );
    assert_eq!(out, json!([0, 1, false]));
}

#[test]
fn editor_test_refresh_pauses_for_editor() {
    let out = scene(
        "/tasks",
        r#"
            const gets = () => calls.filter(c => c.url === "/here").length;
            answer(c => c.url === "/here" ? [200, page] : c.url.startsWith("/edit?id=") ? [200, {task, projects}] : [404, {}]);
            const out = {};
            later(10000); await tick(); out.closed = gets();
            await click(row(12)); later(65000); await tick(); out.open = gets(); out.kept = editor() !== null;
            await click(editor().querySelector("[data-op=cancel]")); out.gone = editor() === null;
            later(65000); await tick(); out.after = gets();
            return out;"#,
        editing(),
    );
    assert_eq!(out, json!({"closed": 1, "open": 1, "kept": true, "gone": true, "after": 2}));
}

#[test]
fn editor_test_editor_opens_under_row_and_saves_changed_fields() {
    let out = scene(
        "/tasks",
        r#"
            const out = {};
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? [200, {ok: true, item: {}}]
                        : c.url === "/here" ? [200, page] : [404, {}]);
            await click(row(12));
            const f = editor(), get = calls.at(-1);
            out.get = [get.method, get.url, get.headers["X-Engram-Edit"]];
            out.under = row(12).parentNode.kids.indexOf(f.parentNode) - row(12).parentNode.kids.indexOf(row(12));
            out.filled = [field(f, "title").value, field(f, "day").value, String(field(f, "project_id").value),
                          f.querySelector("fieldset").disabled];
            out.groups = f.querySelectorAll("optgroup").map(g => [g.getAttribute("label"), g.children.map(o => o.textContent)]);
            out.full = f.querySelector(".full").getAttribute("href");
            field(f, "title").value = "API 다 붙이기 ";
            out.prevented = await submit(f);
            const post = calls.filter(c => c.url === "/edit").at(-1);
            out.post = [post.headers["X-Engram-Edit"], post.headers["Content-Type"], post.body];
            out.closed = editor() === null; out.reloaded = calls.at(-1).url;
            await click(row(13)); await click(row(13)); out.toggled = editor() === null;
            await click(row(12)); field(editor(), "day").value = "2026-10-28";
            await click(editor().querySelector("[data-op=undate]")); out.undated = field(editor(), "day").value;
            await submit(editor()); out.undate = calls.filter(c => c.url === "/edit").at(-1).body;
            await click(row(12)); await submit(editor()); out.same = [calls.filter(c => c.url === "/edit").length, editor() === null];
            return out;"#,
        editing(),
    );
    assert_eq!(out["get"], json!(["GET", "/edit?id=12", "1"]));
    assert_eq!(out["under"], 1);
    assert_eq!(out["filled"], json!(["API 붙이기", "2026-10-27", "1", false]));
    assert_eq!(out["groups"], json!([["프로젝트", ["engram", "가계 부"]], ["거래처", ["거래처 가"]]]));
    assert_eq!(out["full"], "/item/12");
    assert_eq!(out["prevented"], true);
    assert_eq!(out["post"], json!(["1", "application/json", {"op": "set", "id": 12, "version": 3, "title": "API 다 붙이기"}]));
    assert_eq!([&out["closed"], &out["reloaded"], &out["toggled"]], [&json!(true), &json!("/here"), &json!(true)]);
    assert_eq!(out["undated"], "");
    assert_eq!(out["undate"], json!({"op": "set", "id": 12, "version": 3, "day": null}));
    assert_eq!(out["same"], json!([2, true]));
}

#[test]
fn editor_test_saved_cell_is_clean_when_refresh_fails() {
    let out = task_scene(&live(
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 12, version: 5}}] : [500, {}]);
            const f = document.querySelector("form.iedit"), t = fieldOf(f, "title");
            await edit(f, "title", "새 제목");
            await openCell(f, "title");
            await leave(t);
            return {base: t.defaultValue, posts: posts().length, version: f.dataset.version};"#,
    ));
    assert_eq!(out, json!({"base": "새 제목", "posts": 1, "version": "5"}));
}

#[test]
fn editor_test_undo_brings_back_the_stored_text() {
    let later = Web::start(editor_routes()).body("/tasks");
    let out = scene(
        "/tasks",
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {version: 4}}] : c.url === "/here" ? [200, later]
                        : c.url.startsWith("/edit?id=") ? [200, {task, projects}] : [404, {}]);
            await click(row(12));
            const f = editor();
            field(f, "day").value = "2026-10-30"; field(f, "body").value = "새 본문";
            await submit(f);
            await click(document.querySelector("button.undo"));
            return calls.filter(c => c.url === "/edit").at(-1).body;"#,
        json!({"later": later, "task": with(&edit_task(), json!({"body": "줄\n"})), "projects": edit_projects()}),
    );
    assert_eq!(out["body"], "줄\n");
}

#[test]
fn editor_test_editor_answers() {
    let t = today();
    let mut tasks = t["tasks"].as_array().unwrap().clone();
    tasks[0] = with(&tasks[0], json!({"title": "API 다 붙였음"}));
    let later = Web::start(board().set(today_api(), with(&t, json!({"tasks": tasks})))).body("/tasks");
    let out = scene(
        "/tasks",
        r#"
            const out = {}, posts = () => calls.filter(c => c.url === "/edit");
            const reply = (status, body) => answer(c => c.url === "/edit" ? [status, body] : c.url === "/here" ? [200, later]
                                                    : c.url.startsWith("/edit?id=") ? [200, {task, projects}] : [404, {}]);
            reply(504, {error: "api_timeout"});
            await click(row(12));
            const f = editor();
            field(f, "title").value = "API 다 붙이기";
            await submit(f);
            out.timeout = [said(f), editor() === f, row(12).textContent, field(f, "title").value];
            reply(500, {error: "internal"}); await submit(f); out.internal = said(f);
            reply(502, {error: "api_down"}); await submit(f); out.down = said(f);
            answer(() => [0, {}]); await submit(f); out.offline = said(f);
            reply(422, {error: "secret"}); await submit(f); out.secret = [said(f), field(f, "title").value];
            reply(409, {error: "unknown_project"}); await submit(f); out.project = said(f);
            reply(409, {error: "version_conflict", item: {...task, version: 5, title: "mybot 이 바꾼 제목", day: "2026-10-28"}});
            await submit(f);
            out.conflict = [said(f), f.querySelector(".clash").textContent, field(f, "title").value, field(f, "day").value];
            reply(200, {ok: true, item: {}}); field(f, "day").value = "2026-10-30"; await submit(f);
            out.after = posts().at(-1).body;
            out.versions = posts().map(c => c.body.version);
            answer(c => c.url.startsWith("/edit?id=") ? [403, {error: "view_only"}] : [404, {}]);
            await click(row(13));
            const g = editor();
            out.viewOnly = [g.classList.contains("ro"), said(g), g.querySelector(".full").getAttribute("href")];
            answer(c => c.url.startsWith("/edit?id=") ? [502, {error: "api_down"}] : [404, {}]);
            await click(row(7)); out.cannotOpen = [editor().classList.contains("ro"), said(editor())];
            answer(c => c.url.startsWith("/edit?id=") ? [404, {error: "not_found"}] : [404, {}]);
            await click(row(13)); out.gone = said(editor());
            return out;"#,
        json!({"later": later, "task": edit_task(), "projects": edit_projects()}),
    );
    let (maybe, down) = (say("api_timeout"), say(""));
    assert_eq!(out["timeout"].as_array().unwrap()[..2], [json!(maybe), json!(true)]);
    assert!(out["timeout"][2].as_str().unwrap().contains("API 다 붙였음"), "{}", out["timeout"][2]);
    assert_eq!(out["timeout"][3], "API 다 붙이기");
    assert_eq!([&out["internal"], &out["down"], &out["offline"]], [&json!(maybe), &json!(down), &json!(down)]);
    assert_eq!(out["secret"], json!([say("secret"), "API 다 붙이기"]));
    assert_eq!(out["project"], say("unknown_project"));
    // 고친 제목은 남고 지금 값을 안내하며, 안 고친 날짜는 지금 값이 된다
    assert_eq!(out["conflict"], json!([say("kept_text"), "지금 저장된 값: 제목 'mybot 이 바꾼 제목'", "API 다 붙이기", "2026-10-28"]));
    assert_eq!(out["after"], json!({"op": "set", "id": 12, "version": 5, "title": "API 다 붙이기", "day": "2026-10-30"}));
    assert_eq!(out["versions"], json!([3, 3, 3, 3, 3, 3, 3, 5]));
    assert_eq!(out["viewOnly"], json!([true, say("view_only"), "/item/13"]));
    assert_eq!(out["cannotOpen"], json!([true, down]));
    assert_eq!(out["gone"], say("not_found"));
}

#[test]
fn editor_test_done_and_drop() {
    let out = scene(
        "/tasks",
        r#"
            const out = {};
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? [200, {ok: true, item: {}}]
                        : c.url === "/here" ? [200, page] : [404, {}]);
            await click(row(20)); await click(editor().querySelector("[data-op=drop]"));
            const dropped = row(20);
            out.drop = [calls.filter(c => c.url === "/edit").at(-1).body, dropped.className, dropped.children.map(x => x.textContent),
                        editor() === null, calls.at(-1).url];
            await click(row(12)); await click(editor().querySelector("[data-op=done]"));
            out.done = [calls.filter(c => c.url === "/edit").at(-1).body, editor() === null, calls.at(-1).url];
            return out;"#,
        editing(),
    );
    assert_eq!(out["drop"], json!([{"op": "drop", "id": 20, "version": 3}, "dropped", ["", "밀린 일밀림", "취소"], true, "/edit"]));
    assert_eq!(out["done"], json!([{"op": "done", "id": 12, "version": 3}, true, "/here"]));
}

#[test]
fn editor_test_add_request_id() {
    let out = scene(
        "/inbox",
        r#"
            const posts = () => calls.filter(c => c.url === "/edit").map(c => c.body);
            const reply = (status, body) => answer(c => c.url === "/edit" ? [status, body] : c.url === "/here" ? [200, page] : [404, {}]);
            const out = {};
            let inbox = document.querySelector("form.add");
            await submit(inbox); out.empty = posts().length;
            reply(504, {error: "api_timeout"});
            await type(field(inbox, "title"), "우유 사기");
            await submit(inbox); out.timeout = [said(inbox), field(inbox, "title").value];
            await submit(inbox);
            reply(409, {error: "source_key_reused"}); field(inbox, "title").value = "우유 두 개 사기";
            await submit(inbox); out.reused = said(inbox);
            reply(200, {ok: true, item: {id: 99}}); await submit(inbox);
            inbox = document.querySelector("form.add");
            out.cleared = [field(inbox, "title").value, said(inbox), calls.at(-1).url];
            await type(field(inbox, "title"), "빵 사기"); await submit(inbox);
            out.posts = posts();
            return out;"#,
        json!({}),
    );
    assert_eq!(out["empty"], 0);
    assert_eq!(out["timeout"], json!([say("api_timeout"), "우유 사기"]));
    assert_eq!(out["reused"], say("source_key_reused"));
    assert_eq!(out["cleared"], json!(["", "", "/here"]));
    let mut bodies = out["posts"].as_array().unwrap().clone();
    let titles: Vec<&str> = bodies.iter().map(|b| b["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["우유 사기", "우유 사기", "우유 두 개 사기", "우유 두 개 사기", "빵 사기"]);
    let ids: Vec<Value> = bodies.iter_mut().map(|b| pop(b, "request_id")).collect();
    for rid in &ids {
        assert_rid(rid);
    }
    assert_eq!(ids[0], ids[1]);
    assert_eq!(ids[1], ids[2]);
    assert!(ids[2] != ids[3] && ids[3] != ids[4] && ids[2] != ids[4], "{ids:?}");
    assert_eq!(bodies[0], json!({"op": "add", "title": "우유 사기"}));
    let mut day = scene(
        &at_page(),
        r#"
            const posts = () => calls.filter(c => c.url === "/edit").map(c => c.body);
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 1}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const form = document.querySelector("form.add");
            await type(field(form, "title"), "편지 쓰기");
            fire("submit", form); fire("submit", form); await settle();
            return posts();"#,
        json!({}),
    );
    assert_eq!(day.as_array().unwrap().len(), 1);
    assert_rid(&pop(&mut day[0], "request_id"));
    assert_eq!(day[0], json!({"op": "add", "title": "편지 쓰기", "day": AT}));
}

#[test]
fn editor_test_focus_goes_into_editor_and_back_to_the_row() {
    let t = today();
    let rest = t["tasks"].as_array().unwrap()[1..].to_vec();
    let gone = Web::start(board().set(today_api(), with(&t, json!({"tasks": rest})))).body("/tasks");
    let out = scene(
        "/tasks",
        r#"
            const out = {}, at = () => document.activeElement, id = () => at().getAttribute("data-id");
            let next = page;
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? [200, {ok: true, item: {...task, version: 4}}]
                        : c.url === "/here" ? [200, next] : [404, {}]);
            await click(row(12)); out.opened = at() === field(editor(), "title");
            await press(field(editor(), "title"), "Escape"); out.esc = [editor() === null, at() === row(12)];
            await click(row(12)); await click(editor().querySelector("[data-op=cancel]")); out.cancel = at() === row(12);
            await click(row(12)); await click(row(12)); out.again = at() === row(12);
            const old = row(12);
            await click(row(12)); field(editor(), "title").value = "API 다 붙이기"; await submit(editor());
            out.saved = [id(), at() !== old, at() === row(12)];
            next = gone;
            await click(row(12)); await click(editor().querySelector("[data-op=done]"));
            out.left = [row(12) === null, id()];
            await click(row(20)); await click(editor().querySelector("[data-op=drop]")); out.drop = id();
            return out;"#,
        json!({"gone": gone, "task": edit_task(), "projects": edit_projects()}),
    );
    assert_eq!(
        out,
        json!({"opened": true, "esc": [true, true], "cancel": true, "again": true,
                           "saved": ["12", true, true], "left": [true, "13"], "drop": "20"})
    );
}

#[test]
fn editor_test_changed_editor_is_never_dropped_silently() {
    // 바뀐 칸이 있으면 Esc, 다른 줄, 다른 단추, 링크, 다른 칸의 Enter 가 칸을 닫지 않는다. 버리는 길은 「취소」 하나다
    let ask = "수정한 내용이 있어요. 저장하거나 닫기를 눌러 주세요.";
    let out = scene(
        &at_page(),
        r#"
            const out = {}, title = () => field(editor(), "title"), kept = () => [title()?.value, said(editor())];
            const posts = () => calls.filter(c => c.url === "/edit").length, leave = () => fire("beforeunload", document.querySelector("body")).defaultPrevented;
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? [200, {ok: true, item: {...task, version: 9}}]
                        : c.url === "/here" ? [200, page] : [404, {}]);
            await click(row(5)); title().value = "고치는 중";
            await press(title(), "Escape"); out.esc = kept();
            const gets = calls.length;
            await click(row(4)); out.other = [...kept(), calls.length === gets];
            await press(row(4), "Enter"); out.enter = [...kept(), calls.length === gets];
            await click(row(5)); out.same = kept();
            await click(row(4).querySelector("button.tick")); out.tick = [...kept(), posts()];
            const add = document.querySelector("form.add");
            await type(field(add, "title"), "새 일"); await submit(add); out.add = [...kept(), posts(), field(add, "title").value];
            field(add, "title").value = "";
            out.link = [fire("click", document.querySelector("a.more")).defaultPrevented, ...kept()];
            out.leave = leave();
            title().value = task.title;
            await press(title(), "Escape"); out.back = [editor() === null, leave()];
            await click(row(5)); title().value = "또 고침";
            await click(editor().querySelector("[data-op=cancel]")); out.cancel = [editor() === null, posts()];
            return out;"#,
        editing(),
    );
    assert_eq!(
        out,
        json!({"esc": ["고치는 중", ask], "other": ["고치는 중", ask, true], "enter": ["고치는 중", ask, true],
                           "same": ["고치는 중", ask], "tick": ["고치는 중", ask, 0], "add": ["고치는 중", ask, 0, "새 일"],
                           "link": [true, "고치는 중", ask], "leave": true, "back": [true, false], "cancel": [true, 0]})
    );
}

#[test]
fn editor_test_bulk_drop_offers_undo() {
    let out = scene_with(
        &at_page(),
        bulk_routes(),
        r##"
            const out = {}, card = () => document.querySelector(".card.task"), toast = () => document.querySelector("#undo");
            const posts = () => calls.filter(c => c.url === "/edit").map(c => c.body);
            let fail = false;
            answer(c => c.url === "/here" ? [200, page] : c.url.startsWith("/edit?id=") ? [200, {task: {id: 0, version: 5, day: "2026-10-28", status: "todo"}, projects: []}]
                        : c.url === "/edit" ? (fail && c.body.id === 36 ? [409, {error: "version_conflict"}] : [200, {ok: true, item: {version: c.body.id + 100}}]) : [404, {}]);
            await click(card().querySelector("button.pick"));
            await click(card().querySelector('button[data-to="drop"]'));
            out.toast = toast().textContent;
            out.said = card().querySelector(".said").textContent;
            const before = posts().length;
            await click(toast().querySelector("button.undo"));
            out.undone = posts().slice(before);
            out.hidden = toast().hidden;
            await click(card().querySelector("button.pick"));
            await click(card().querySelector('button[data-to="drop"]'));
            const again = posts().length;
            fire("keydown", row(31), {key: "z", metaKey: true}); await settle();
            out.cmdz = posts().slice(again).map(b => [b.op, b.id]);
            await click(card().querySelector("button.pick"));
            await click(card().querySelector('button[data-to="drop"]'));
            fail = true;
            await click(toast().querySelector("button.undo"));
            out.partial = [toast().hidden, toast().textContent];
            return out;"##,
        Value::Null,
        json!({}),
    );
    assert_eq!(out["toast"], "5개를 취소했어요. 되돌리기");
    assert_eq!(out["said"], ""); // 같은 말을 두 곳에 두지 않는다
    let undone = out["undone"].as_array().unwrap();
    let mut ids: Vec<i64> = undone.iter().map(|b| b["id"].as_i64().unwrap()).collect();
    ids.sort_unstable();
    assert_eq!(ids, [31, 32, 33, 34, 36]);
    for b in undone {
        assert_eq!(b, &json!({"op": "reopen", "id": b["id"], "version": b["id"].as_i64().unwrap() + 100}));
    }
    assert_eq!(out["hidden"], true);
    let mut cmdz = out["cmdz"].as_array().unwrap().clone();
    cmdz.sort_by_key(|p| p[1].as_i64());
    assert_eq!(cmdz, [31, 32, 33, 34, 36].map(|i| json!(["reopen", i])));
    assert_eq!(out["partial"], json!([false, say("version_conflict")]));
}

#[test]
fn editor_test_moving_a_task_says_where_and_can_be_undone() {
    let out = scene(
        "/tasks",
        r##"
            const out = {}, toast = () => document.querySelector("#undo"), posts = () => calls.filter(c => c.url === "/edit").map(c => c.body);
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? [200, {ok: true, item: {...task, version: c.body.version + 1}}]
                        : c.url === "/here" ? [200, page] : [404, {}]);
            const edit = async set => { await click(row(12)); for (const [k, v] of Object.entries(set)) field(editor(), k).value = v; await submit(editor()); };
            await edit({title: "제목만"}); out.titleOnly = toast() === null;
            await edit({day: "2026-11-20"}); out.day = toast().textContent;
            await click(toast().querySelector("button.undo")); out.undone = [posts().at(-1), toast().hidden];
            await edit({project_id: "2"}); out.project = toast().textContent;
            fire("keydown", row(13), {key: "z", metaKey: true}); await settle(); out.cmdz = posts().at(-1);
            await edit({day: "", project_id: ""}); out.nowhere = toast().textContent;
            await click(toast().querySelector("button.undo")); out.nowhereBack = posts().at(-1);
            await edit({title: "새 제목", day: "2026-11-21"}); out.titled = toast().textContent;
            await click(toast().querySelector("button.undo")); out.titledBack = posts().at(-1);
            return out;"##,
        editing(),
    );
    assert_eq!(out["titleOnly"], true);
    assert_eq!(out["day"], "'API 붙이기' 옮겼어요 | 11/20(금). 되돌리기");
    assert_eq!(out["undone"], json!([{"op": "set", "id": 12, "version": 4, "day": "2026-10-27"}, true]));
    assert_eq!(out["project"], "'API 붙이기' 옮겼어요 | 가계 부. 되돌리기");
    assert_eq!(out["cmdz"], json!({"op": "set", "id": 12, "version": 4, "project_id": 1}));
    assert_eq!(out["nowhere"], "'API 붙이기' 옮겼어요 | 날짜 없음 | 인박스. 되돌리기");
    assert_eq!(out["nowhereBack"], json!({"op": "set", "id": 12, "version": 4, "day": "2026-10-27", "project_id": 1}));
    assert_eq!(out["titled"], "'새 제목' 옮겼어요 | 11/21(토). 되돌리기");
    assert_eq!(out["titledBack"], json!({"op": "set", "id": 12, "version": 4, "title": "API 붙이기", "day": "2026-10-27"}));
}

#[test]
fn editor_test_moved_notice_shows_year_only_when_not_this_year() {
    let out = scene(
        &at_page(),
        r##"
            const toast = () => document.querySelector("#undo");
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? [200, {ok: true, item: {...task, version: 4}}]
                        : c.url === "/here" ? [200, page] : [404, {}]);
            await click(row(5)); field(editor(), "day").value = "2027-01-05"; await submit(editor());
            return toast().textContent;"##,
        editing(),
    );
    assert_eq!(out, "'API 붙이기' 옮겼어요 | 2027년 1/5(화). 되돌리기");
}

#[test]
fn editor_test_refused_move_offers_no_undo() {
    let out = scene(
        "/tasks",
        r##"
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? [422, {error: "secret"}]
                        : c.url === "/here" ? [200, page] : [404, {}]);
            await click(row(12)); field(editor(), "day").value = "2026-11-20"; await submit(editor());
            return [document.querySelector("#undo") === null, editor() !== null];"##,
        editing(),
    );
    assert_eq!(out, json!([true, true]));
}

#[test]
fn editor_test_preview_shows_year_only_when_not_this_year() {
    let out = scene_with(
        &at_page(),
        bulk_routes(),
        r#"
            const out = {}, add = document.querySelector("form.add"), ev = document.querySelector("form.evadd");
            const seen = f => f.querySelector(".parse").textContent;
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 1, version: 1}}] : c.url === "/here" ? [200, page] : [404, {}]);
            await type(field(add, "title"), "보고서 10/1"); out.past = seen(add);
            await type(field(add, "title"), "보고서 11/1"); out.ahead = seen(add);
            await type(field(add, "title"), "보고서 내일"); out.tomorrow = seen(add);
            await type(ev.querySelector("input"), "10/1 15:00 회의"); out.event = seen(ev);
            await submit(ev); out.said = seen(document.querySelector("form.evadd"));
            await type(field(document.querySelector("form.add"), "title"), "보고서 10/1 +engram"); await submit(document.querySelector("form.add"));
            out.added = seen(document.querySelector("form.add"));
            return out;"#,
        Value::Null,
        json!({}),
    );
    assert_eq!(out["past"], "Enter로 추가 '보고서' | 2027년 10/1(금)");
    assert_eq!(out["ahead"], "Enter로 추가 '보고서' | 11/1(일)");
    assert_eq!(out["tomorrow"], "Enter로 추가 '보고서' | 10/30(금)");
    assert_eq!(out["event"], "Enter로 추가 '회의' | 2027년 10/1(금) 15:00");
    assert_eq!(out["said"], "추가했어요. '회의' | 2027년 10/1(금) 15:00");
    assert_eq!(out["added"], "추가했어요. '보고서' | 2027년 10/1(금) | +engram");
}

#[test]
fn editor_test_find_opens_with_the_cursor_in_it() {
    let out = scene(
        &at_page(),
        r#"
            const d = document.querySelector("details.find"), s = d.querySelector("summary"), i = d.querySelector("input");
            const first = fire("click", s);
            const out = [first.defaultPrevented, d.open === true, document.activeElement === i];
            out.push(fire("click", s).defaultPrevented);   // 닫는 것은 브라우저에 맡긴다
            return out;"#,
        json!({}),
    );
    assert_eq!(out, json!([true, true, true, false]));
}

#[test]
fn editor_test_daily_field_says_saved_then_clears() {
    let routes = daily_routes(&[weather(json!({"오전": "맑음"}))]);
    let out = scene_with(
        &at_page(),
        routes,
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {}}] : [404, {}]);
            const f = document.querySelector("form.fill"), input = field(f, "오후");
            input.value = "눈"; fire("change", input); await settle();
            const saved = said(f); timers.splice(0).forEach(t => t());
            return [saved, said(f)];"#,
        Value::Null,
        json!({}),
    );
    assert_eq!(out, json!(["저장했어요.", ""]));
}

/// node 쪽(고치면 저장 단추가 켜짐)만. 나머지는 `board_editor.rs` 의 같은 이름 시험.
#[test]
fn editor_test_routine_page_titles_once_and_lights_save_when_changed_scene() {
    let routes = editor_routes().set("/routines", settings());
    let out = scene_with(
        "/routines",
        routes,
        r#"
            const f = document.querySelector("form.routine"), before = f.classList.contains("dirty");
            await type(f.querySelector("input"), "피아노 연습");
            return [before, f.classList.contains("dirty")];"#,
        Value::Null,
        json!({}),
    );
    assert_eq!(out, json!([false, true]));
}

#[test]
fn editor_test_unfinished_date_is_not_sent_as_cleared() {
    let out = scene(
        "/tasks",
        r#"
            const out = {}, posts = () => calls.filter(c => c.url === "/edit").map(c => c.body);
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? [200, {ok: true, item: task}]
                        : c.url === "/here" ? [200, page] : [404, {}]);
            await click(row(12));
            const f = editor(), day = field(f, "day");
            day.value = ""; day.validity = {badInput: true};
            await submit(f); out.blocked = [posts().length, said(f), editor() === f];
            await click(f.querySelector("[data-op=done]")); out.done = posts().length;
            day.validity = {badInput: false}; await submit(f);
            out.cleared = posts();
            return out;"#,
        editing(),
    );
    assert_eq!(out["blocked"], json!([0, say("bad_day"), true]));
    assert_eq!(out["done"], 0);
    assert_eq!(out["cleared"], json!([{"op": "set", "id": 12, "version": 3, "day": null}]));
}

#[test]
fn editor_test_refresh_waits_while_add_field_has_focus() {
    let out = scene(
        &at_page(),
        r#"
            const gets = () => calls.filter(c => c.url === "/here").length, out = {};
            answer(c => c.url === "/here" ? [200, page] : [404, {}]);
            const [inbox] = document.querySelectorAll("form.add");
            field(inbox, "title").focus(); later(65000); await tick(); out.focused = gets();
            field(inbox, "title").blur(); later(65000); await tick(); out.left = gets();
            return out;"#,
        json!({}),
    );
    assert_eq!(out, json!({"focused": 0, "left": 1}));
}

#[test]
fn editor_test_add_keeps_typing_place_and_other_text() {
    let base = || daily_routes(&[weather(json!({"오후": "비"}))]);
    let p = base().body(DAY_PATH);
    let mut tasks = vec![ptask(99, "우유 사기", AT, json!({}))];
    tasks.extend(p["tasks"].as_array().unwrap().iter().cloned());
    let later = Web::start(base().set(DAY_PATH, with(&p, json!({"tasks": tasks})))).body(&at_page());
    let out = scene_with(
        &at_page(),
        base(),
        r#"
            const out = {};
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 99}}] : c.url === "/here" ? [200, later] : [404, {}]);
            const add = document.querySelector("form.add");
            const fill = document.querySelector("form.fill");
            const cell = field(fill, "오후");
            cell.value = "눈";
            field(add, "title").focus();
            await type(field(add, "title"), "우유 사기");
            await submit(add);
            const add2 = document.querySelector("form.add");
            const fill2 = document.querySelector("form.fill");
            out.kept = [add2 === add, document.activeElement === field(add2, "title"), field(add2, "title").value];
            out.other = [fill2 === fill, field(fill2, "오후").value];
            out.fresh = row(99) !== null;
            return out;"#,
        Value::Null,
        json!({"later": later}),
    );
    assert_eq!(out, json!({"kept": [true, true, ""], "other": [true, "눈"], "fresh": true}));
}

#[test]
fn editor_test_done_and_drop_save_typed_changes_first() {
    let out = scene(
        "/tasks",
        r#"
            const out = {}, posts = () => calls.filter(c => c.url === "/edit").map(c => c.body);
            const reply = f => answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? f(c.body)
                                           : c.url === "/here" ? [200, page] : [404, {}]);
            reply(b => [200, {ok: true, item: {...task, version: b.version + 1}}]);
            await click(row(12)); field(editor(), "title").value = "API 다 붙이기"; field(editor(), "day").value = "2026-10-28";
            await click(editor().querySelector("[data-op=done]"));
            out.done = [posts(), editor() === null];
            reply(b => b.op === "set" ? [422, {error: "secret"}] : [200, {ok: true, item: task}]);
            await click(row(13)); field(editor(), "title").value = "password=x1";
            await click(editor().querySelector("[data-op=drop]"));
            out.refused = [posts().slice(2), said(editor()), field(editor(), "title").value, row(13).className];
            reply(b => b.op === "set" ? [200, {ok: true, item: {...task, version: 8}}] : [502, {error: "api_down"}]);
            await click(editor().querySelector("[data-op=cancel]"));
            await click(row(7)); field(editor(), "title").value = "가계부 정리";
            await click(editor().querySelector("[data-op=done]"));
            out.half = [said(editor()), editor() !== null];
            reply(b => [200, {ok: true, item: {...task, version: 9}}]);
            await click(editor().querySelector("[data-op=done]"));
            out.retry = posts().slice(3);
            return out;"#,
        editing(),
    );
    assert_eq!(
        out["done"],
        json!([[{"op": "set", "id": 12, "version": 3, "title": "API 다 붙이기", "day": "2026-10-28"},
                                    {"op": "done", "id": 12, "version": 4}], true])
    );
    assert_eq!(
        out["refused"],
        json!([[{"op": "set", "id": 13, "version": 3, "title": "password=x1"}], say("secret"),
                                      "password=x1", "open"])
    );
    assert_eq!(out["half"], json!([say(""), true]));
    assert_eq!(
        out["retry"],
        json!([{"op": "set", "id": 7, "version": 3, "title": "가계부 정리"}, {"op": "done", "id": 7, "version": 8},
                                    {"op": "done", "id": 7, "version": 8}])
    );
}

/// node 쪽(닫힌 줄에서 다시 열기)만. 나머지는 `board_editor.rs` 의 같은 이름 시험.
#[test]
fn editor_test_reopen_offered_on_closed_rows_scene() {
    let out = scene(
        "/inbox",
        r#"
            const out = {}, shut = () => editor().classList.contains("shut");
            let status = "todo";
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task: {...task, status}, projects}] : c.url === "/edit" ? [200, {ok: true, item: task}]
                        : c.url === "/here" ? [200, page] : [404, {}]);
            await click(row(5)); out.open = shut();
            status = "blocked"; await click(row(4)); out.blocked = shut();
            status = "done"; await click(row(151)); out.done = shut();
            status = "cancelled"; await click(row(9)); out.dropped = shut();
            await click(editor().querySelector("[data-op=reopen]"));
            out.post = calls.filter(c => c.url === "/edit").at(-1).body;
            out.after = [editor() === null, calls.at(-1).url, document.activeElement.getAttribute("data-id")];
            return out;"#,
        editing(),
    );
    assert_eq!(
        out,
        json!({"open": false, "blocked": false, "done": true, "dropped": true,
                           "post": {"op": "reopen", "id": 9, "version": 3}, "after": [true, "/here", "9"]})
    );
}

#[test]
fn editor_test_drop_marks_every_copy_of_the_row() {
    let moved = with(&inbox_view(AT), json!({"todo": [item(5, "새 인박스 제목", json!({"project": null, "day": AT}))]}));
    let later = Web::start(
        editor_routes().set(INBOX_API, moved).set(DAY_PATH, with(&p29(), json!({"tasks": [ptask(5, "새 할 일 제목", AT, json!({}))]}))),
    )
    .body(&at_page());
    let out = scene_with(
        &at_page(),
        editor_routes().set(INBOX_API, inbox_view(AT)),
        r#"
            const copies = () => document.querySelectorAll('li[data-id="5"]'), out = {};
            const look = () => copies().map(r => r.children.map(x => x.textContent).concat(r.className));
            const reply = f => answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? f(c.body)
                                           : c.url === "/here" ? [200, later] : [404, {}]);
            reply(b => [504, {error: "api_timeout"}]);
            await click(copies()[0]); field(editor(), "title").value = "고친 제목"; await submit(editor());
            out.timeout = look();
            reply(b => [200, {ok: true, item: {...task, version: b.version + 1}}]);
            await click(editor().querySelector("[data-op=drop]"));
            const btn = copies()[0].querySelector("button.tick");
            out.drop = look();
            out.btn = [btn.dataset.op, btn.getAttribute("aria-label"), btn.textContent];
            await click(btn);
            out.reopen = calls.filter(c => c.url === "/edit").at(-1).body;
            return out;"#,
        Value::Null,
        json!({"later": later, "task": edit_task(), "projects": edit_projects()}),
    );
    assert_eq!(out["timeout"], json!([["", "새 할 일 제목", "오늘까지", "open"]]));
    assert_eq!(out["drop"], json!([["", "고친 제목", "취소", "dropped"]]));
    assert_eq!(out["btn"], json!(["reopen", "다시 열기", ""]));
    assert_eq!(out["reopen"], json!({"op": "reopen", "id": 5, "version": 3}));
}

#[test]
fn editor_test_tick_finishes_and_refocuses() {
    let out = scene(
        &at_page(),
        r#"
            const edits = () => calls.filter(c => c.url.startsWith("/edit"));
            const out = {};
            answer(c => c.url.startsWith("/edit?id=") ? [200, {task, projects}] : c.url === "/edit" ? [200, {ok: true, item: {}}]
                        : c.url === "/here" ? [200, page] : [404, {}]);
            // 일간 목록의 마지막 줄은 5번이다. 그 앞 줄을 끝내면 다음 줄로, 마지막 줄을 끝내면 추가 칸으로 간다
            await click(row(4).querySelector("button.tick"));
            out.calls = edits().slice(0, 2).map(c => [c.method, c.url, c.body ?? null]);
            out.focus = document.activeElement === row(5).querySelector("button.tick");
            await click(row(5).querySelector("button.tick"));
            out.last = document.activeElement === document.querySelector("form.add").querySelector("input");
            await click(row(7).querySelector("button.tick"));
            out.reopen = [edits().at(-1).body, document.activeElement === row(7).querySelector("button.tick")];
            await click(row(5).children[1]);
            out.opened = editor() !== null;
            answer(c => c.url.startsWith("/edit?id=") ? [403, {error: "view_only"}] : [404, {}]);
            const btn = row(5).querySelector("button.tick");
            await click(btn);
            out.view = [btn.disabled, said(row(5).closest("section"))];
            return out;"#,
        editing(),
    );
    assert_eq!(out["calls"], json!([["GET", "/edit?id=4", null], ["POST", "/edit", {"op": "done", "id": 4, "version": 3}]]));
    assert_eq!(out["focus"], true);
    assert_eq!(out["last"], true);
    assert_eq!(out["reopen"], json!([{"op": "reopen", "id": 7, "version": 3}, true]));
    assert_eq!(out["opened"], true);
    assert_eq!(out["view"], json!([false, say("view_only")]));
}

/// 답을 기다리지 않고 줄이 먼저 바뀐다. 거절되면 누르기 전 모습으로 돌아간다.
#[test]
fn editor_test_tick_marks_the_row_before_the_answer() {
    let out = scene(
        &at_page(),
        r#"
            let open; const gate = new Promise(r => { open = r; }), out = {};
            const look = id => [row(id).className, row(id).querySelector("button.tick").getAttribute("aria-pressed")];
            answer(async () => { await gate; return [403, {error: "view_only"}]; });
            out.before = [look(5), look(7)];
            await click(row(5).querySelector("button.tick"));
            await click(row(7).querySelector("button.tick"));
            out.waiting = [look(5), look(7), calls.map(c => c.url)];
            open(); await settle();
            out.refused = [look(5), look(7)];
            return out;"#,
        editing(),
    );
    assert_eq!(out["before"], json!([["open", "false"], ["done", "true"]]));
    assert_eq!(out["waiting"], json!([["done", "true"], ["open", "false"], ["/edit?id=5", "/edit?id=7"]]));
    assert_eq!(out["refused"], out["before"]);
}

#[test]
fn editor_test_fill_cell_saves_without_leaving() {
    let routes = daily_routes(&[weather(json!({"오후": "비"}))]);
    let mut out = scene_with(
        &at_page(),
        routes,
        r#"
            const posts = () => calls.filter(c => c.url === "/edit").map(c => c.body);
            let reply = [200, {ok: true, item: {id: 50}}];
            answer(c => c.url === "/edit" ? reply : [404, {}]);
            const input = field(document.querySelector("form.fill"), "오후");
            const out = {};
            input.value = "눈";
            fire("change", input); await settle();
            out.first = posts().at(-1);
            out.def = input.defaultValue;
            out.navigated = calls.some(c => c.url === "/here");
            input.value = "";
            fire("change", input); await settle();
            out.cleared = posts().at(-1).value;
            input.value = "맑음";
            const before = posts().length;
            await press(input, "Enter");
            out.enter = posts().length === before + 1 && posts().at(-1).value === "맑음";
            const same = posts().length;
            fire("change", input); await settle();
            out.same = posts().length === same;
            reply = [504, {error: "api_timeout"}];
            input.value = "비";
            fire("change", input); await settle();
            const rid = posts().at(-1).request_id;
            input.value = "흐림";
            fire("change", input); await settle();
            out.reused = posts().at(-1).request_id === rid;
            reply = [200, {ok: true, item: {id: 50}}];
            input.value = "개임";
            fire("change", input); await settle();
            input.value = "맑음";
            fire("change", input); await settle();
            out.fresh = posts().at(-2).request_id !== posts().at(-1).request_id;
            const n = calls.length;
            out.prevented = await submit(document.querySelector("form.fill"));
            out.still = calls.length === n;
            return out;"#,
        Value::Null,
        json!({}),
    );
    assert_rid(&pop(&mut out["first"], "request_id"));
    assert_eq!(out["first"], json!({"op": "fill", "type": "날씨", "day": AT, "name": "오후", "value": "눈"}));
    assert_eq!(out["def"], "눈");
    assert_eq!(out["navigated"], false);
    assert_eq!(out["cleared"], "");
    assert_eq!([&out["enter"], &out["same"], &out["reused"], &out["fresh"], &out["prevented"], &out["still"]], [true; 6]);
}

#[test]
fn editor_test_check_button_sends_check_and_redraws() {
    let walked =
        routines(AT, AT, vec![routine("r1", "피아노", json!(["free"]), "active"), routine("r2", "산책", json!(["done"]), "active")]);
    let after = Web::start(board().set(R_DAY, walked)).body(&at_page());
    let out = scene_with(
        &at_page(),
        board().set(R_DAY, day_routines()),
        r#"
            const posts = () => calls.filter(c => c.url === "/edit").map(c => c.body), out = {};
            const btn = k => document.querySelector(`button.chk[data-key="${k}"]`), card = () => document.querySelector("section.routine");
            const reply = (status, body) => answer(c => c.url === "/edit" ? [status, body] : c.url === "/here" ? [200, after] : [404, {}]);
            reply(200, {ok: true, item: {id: 51}});
            await click(btn("r2"));
            out.first = [btn("r2").textContent, btn("r2").getAttribute("aria-pressed"), document.activeElement === btn("r2"), calls.at(-1).url];
            await click(btn("r2"));
            reply(504, {error: "api_timeout"}); await click(btn("r1"));
            out.timeout = [said(card()), btn("r1").disabled, calls.at(-1).url];
            reply(400, {error: "unknown_routine"}); await click(btn("r1"));
            out.unknown = said(card());
            reply(403, {error: "view_only"}); await click(btn("r1"));
            out.view_only = [said(card()), btn("r1").disabled, btn("r2").disabled];
            await click(btn("r2"));
            out.posts = posts();
            return out;"#,
        Value::Null,
        json!({"after": after}),
    );
    assert_eq!(out["first"], json!(["× 산책", "true", true, "/here"]));
    assert_eq!(out["timeout"], json!([say("api_timeout"), false, "/edit"]));
    assert_eq!(out["unknown"], say("unknown_routine"));
    assert_eq!(out["view_only"], json!([say("view_only"), true, true]));
    let mut bodies = out["posts"].as_array().unwrap().clone();
    let ids: Vec<Value> = bodies.iter_mut().map(|b| pop(b, "request_id")).collect();
    for rid in &ids {
        assert_rid(rid);
    }
    let unique: std::collections::HashSet<String> = ids.iter().map(Value::to_string).collect();
    assert_eq!(unique.len(), 5);
    let r1 = json!({"op": "check", "day": AT, "key": "r1", "label": "피아노", "done": true});
    assert_eq!(
        bodies,
        [
            json!({"op": "check", "day": AT, "key": "r2", "label": "산책", "done": true}),
            json!({"op": "check", "day": AT, "key": "r2", "label": "산책", "done": false}),
            r1.clone(),
            r1.clone(),
            r1
        ]
    );
}

/// 답을 기다리지 않고 체크 표시가 먼저 바뀐다. 실패하면 누르기 전 모습으로 돌아간다.
#[test]
fn editor_test_check_button_shows_the_mark_before_the_answer() {
    let out = scene_with(
        &at_page(),
        board().set(R_DAY, day_routines()),
        r#"
            let open; const gate = new Promise(r => { open = r; }), out = {};
            const btn = k => document.querySelector(`button.chk[data-key="${k}"]`);
            const look = () => [btn("r2").getAttribute("aria-pressed"), btn("r2").textContent];
            answer(async () => { await gate; return [504, {error: "api_timeout"}]; });
            out.before = look();
            await click(btn("r2"));
            out.waiting = [...look(), calls.length];
            open(); await settle();
            out.refused = [...look(), btn("r2").disabled];
            return out;"#,
        Value::Null,
        json!({}),
    );
    assert_eq!(out["before"], json!(["false", " 산책"]));
    assert_eq!(out["waiting"], json!(["true", "× 산책", 1]));
    assert_eq!(out["refused"], json!(["false", " 산책", false]));
}

#[test]
fn editor_test_routine_form_sends_changes() {
    let s = settings();
    let mut rows = vec![setting("r1", "피아노", json!([]), "2026-10-29", "paused")];
    rows.extend(s["routines"].as_array().unwrap()[1..].iter().cloned());
    let after = Web::start(board().set("/routines", with(&s, json!({"version": 8, "routines": rows})))).body("/routines");
    let out = scene_with(
        "/routines",
        board().set("/routines", s),
        r#"
            El.prototype.setAttribute = function (n, v) { this.attrs[n] = String(v); };
            const timers = []; globalThis.setTimeout = f => timers.push(f);
            const form = k => document.querySelector(k ? `form.routine[data-key="${k}"]` : "form.routine.new");
            const day = (f, n) => f.querySelector(`[data-d="${n}"]`), act = (f, a) => f.querySelector(`[data-act="${a}"]`);
            const name = (f, text) => { f.querySelector("input").value = text; };
            const posts = () => calls.filter(c => c.url === "/edit").map(c => c.body), gets = () => calls.filter(c => c.url === "/here").length;
            let reply = [200, {ok: true}], shown = page;
            answer(c => c.url === "/edit" ? reply : c.url === "/here" ? [200, shown] : [404, {}]);
            const out = {};
            await click(day(form("r1"), 2));
            out.pressed = [day(form("r1"), 2).getAttribute("aria-pressed"), form("r1").classList.contains("dirty")];
            later(65000); await tick(); out.waits = gets();
            await submit(form("r1"));
            name(form("r2"), " 걷기 "); await submit(form("r2"));
            await submit(form("r3"));
            await click(act(form("r3"), "resume")); await click(act(form("r1"), "pause"));
            await click(act(form("r2"), "remove")); out.armed = [act(form("r2"), "remove").textContent, posts().length];
            later(4000); timers.splice(0).forEach(f => f()); out.disarmed = act(form("r2"), "remove").textContent;
            await click(act(form("r2"), "remove")); later(1000); await click(act(form("r2"), "remove"));
            name(form(), "요가"); await submit(form()); out.no_days = [said(form()), posts().length];
            await click(day(form(), 1)); await click(day(form(), 3)); await submit(form());
            await click(form("r3").querySelector(".every"));
            out.every = [1, 2, 3, 4, 5, 6, 7].map(n => day(form("r3"), n).getAttribute("aria-pressed"));
            reply = [409, {error: "routine_exists"}]; name(form("r2"), "피아노"); await submit(form("r2")); out.taken = said(form("r2"));
            reply = [504, {error: "api_timeout"}]; await submit(form("r2")); out.timeout = said(form("r2"));
            reply = [400, {error: "bad_request", field: "new_name"}]; await submit(form("r2")); out.bad = said(form("r2"));
            out.gets = gets();
            reply = [409, {error: "version_conflict", version: 8, routines: []}]; shown = after;
            await click(day(form("r1"), 3)); await submit(form("r1"));
            out.conflict = [said(form("r1")), act(form("r1"), "resume") !== null, form("r1").dataset.version, gets()];
            name(form(), "요가"); await click(day(form(), 2)); await submit(form());
            out.add_conflict = [said(form()), form().querySelector("input").value, day(form(), 2).getAttribute("aria-pressed")];
            out.posts = posts();
            return out;"#,
        Value::Null,
        json!({"after": after}),
    );
    assert_eq!(out["pressed"], json!(["true", true]));
    assert_eq!(out["waits"], 0);
    assert_eq!(out["armed"], json!(["한 번 더 누르면 삭제돼요", 4]));
    assert_eq!(out["disarmed"], "삭제");
    assert_eq!(out["no_days"], json!([say("bad_routine"), 5]));
    assert_eq!(out["every"], json!(vec!["true"; 7]));
    assert_eq!(
        [&out["taken"], &out["timeout"], &out["bad"]],
        [&json!(say("routine_exists")), &json!(say("api_timeout")), &json!(say("bad_routine"))]
    );
    assert_eq!(out["gets"], 6);
    assert_eq!(out["conflict"], json!([say("kept_text"), true, "8", 7]));
    assert_eq!(out["add_conflict"], json!([say("kept_text"), "요가", "true"]));
    let v = |more: Value| with(&json!({"op": "routine", "version": 7}), more);
    let again = v(json!({"act": "set", "key": "r2", "new_name": "피아노"}));
    assert_eq!(
        out["posts"],
        json!([v(json!({"act": "set", "key": "r1", "days": [1, 2, 5]})), v(json!({"act": "set", "key": "r2", "new_name": "걷기"})),
                                    v(json!({"act": "resume", "key": "r3"})), v(json!({"act": "pause", "key": "r1"})),
                                    v(json!({"act": "remove", "key": "r2"})), v(json!({"act": "add", "name": "요가", "days": [1, 3]})),
                                    again, again, again,
                                    v(json!({"act": "set", "key": "r1", "days": [1, 3, 5]})),
                                    {"op": "routine", "version": 8, "act": "add", "name": "요가", "days": [2]}])
    );
}
