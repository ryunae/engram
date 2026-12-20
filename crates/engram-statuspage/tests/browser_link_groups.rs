//! 연결 묶기·접기·좁히기(2026-12-21, 노트 7-1). 1440px 와 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 연결이 10개를 넘는 노트는 정보 칸의 「연결」 이 종류와 방향별 묶음으로 나뉘고 묶음마다 수가 붙는다. 10줄을 넘는 묶음은 접혀 있다.
//! 위의 칸에 글자를 치면 맞는 줄만 남는다(제목과 부른 문맥에서 찾고 대소문자를 안 가린다). 맞는 줄이 없는 묶음은 숨고 수는 「맞는 수/전체」 다.
//! 칸을 비우면 접고 편 것이 치기 전으로 돌아간다. 친 글자는 쓰던 글로 치지 않고, 화면을 갈아 끼워도 남는다.
//! 편집기의 정보 칸도 같은 묶음이고, 그 칸에서 Enter 를 눌러도 저장을 보내지 않는다. 좁히는 칸은 스크립트가 있는 화면에서만 보인다.

mod common;

use std::cell::Cell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `LINK_GROUPS_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("LINK_GROUPS_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const COND: &str = "in=tag%3A%EB%A9%94%EB%AA%A8&in=who%3Abot";
/// 지금 연결 칸(`BOX` 자리에 칸의 셀렉터). `groups` 는 보이는 묶음의 [id, 머리 줄, 펴졌나], `rows` 는 보이는 줄의 제목이다.
const NOW: &str = r#"(() => { const c = document.querySelector('BOX'), seen = x => x.checkVisibility({contentVisibilityAuto: true}), f = c.querySelector('input.lfind');
  return { groups: [...c.querySelectorAll('details.lgrp')].filter(seen).map(d => [d.id, d.querySelector('summary').textContent, d.open]),
    rows: [...c.querySelectorAll('details.lgrp li')].filter(seen).map(x => x.querySelector('a').textContent),
    none: seen(c.querySelector('.lnone')), value: f.value, dirty: !!dirty(), at: location.pathname,
    over: document.documentElement.scrollWidth - innerWidth,
    wide: [...c.querySelectorAll('summary, li, input')].filter(x => seen(x) && (x.getBoundingClientRect().right > innerWidth + .5 || x.scrollWidth > x.clientWidth + 1)).length }; })()"#;

fn now(p: &mut Page<'_>, sel: &str) -> Value {
    p.eval(&NOW.replace("BOX", sel))
}

fn tree() -> Value {
    json!({"total": 993, "bot": 133, "pinned": 2, "loose": 812, "types": [], "areas": [], "projects": [],
           "tags": [{"tag": "메모", "n": 2}], "today": []})
}

/// 노트 7 의 연결 17개: 나가는 본문 언급 2, 나가는 관련 12(접힘), 들어오는 언급 3(부른 문맥이 붙는다).
fn links() -> Value {
    let row = |id: i64, kind: &str, label: &str, title: &str| {
        json!({"id": id, "kind": kind, "label": label, "props": {},
               "item": {"id": id, "kind": "note", "title": title, "status": "active", "aliases": []}})
    };
    let long = "아주긴제목".repeat(12);
    let mut out = vec![row(101, "mention", "본문 언급", "언급한 노트 A"), row(102, "mention", "본문 언급", &long)];
    out.extend((1..=12).map(|i| row(200 + i, "related", "관련", &if i == 5 { "Tea 블렌딩".to_owned() } else { format!("관련 노트 {i}") })));
    let back = |id: i64, title: &str, text: &str| {
        with(&row(id, "mention", "언급됨", title), json!({"ctx": [{"text": text, "hits": [[0, 8]]}], "ctx_count": 1, "day": "2026-12-04"}))
    };
    json!({"out": out, "in": [back(301, "부른 노트 가", "[[첫 노트]] 를 회의에서 정함"), back(302, "부른 노트 나", "[[첫 노트]] 참고"),
                              back(303, "부른 노트 다", &format!("[[첫 노트]] {}", "띄어쓰기없는긴글".repeat(20)))]})
}

fn web() -> Web {
    let day = now_day();
    let note = with(
        &said(),
        json!({"id": 7, "title": "첫 노트", "body": "첫 노트의 본문\n\n## 재료\n\n닭", "body_parts": 1, "body_part": 1, "project_id": null,
               "tags": ["메모"], "version": 3}),
    );
    let narrowed = with(&notes(), json!({"total": 1, "items": [note_row(7, "첫 노트", json!(["메모"]), "")]}));
    Web::with(
        board()
            .set(format!("/note_tree?day={day}"), tree())
            .set(format!("/note_tree?day={day}&who=bot"), tree())
            .set("/items?kind=note&tag=%EB%A9%94%EB%AA%A8&not_by=user&limit=50", narrowed)
            .set("/shares?item=7", json!([]))
            .set("/item?id=7", note)
            .set("/links?id=7", links()),
        Opts { owner: Some("user"), ..Opts::default() },
    )
}

#[test]
fn many_links_are_grouped_folded_and_narrowed() {
    let w = web();
    let mut c = Checks::new("browser_link_groups.rs");
    let mut b = common::browser();
    let start =
        json!([["lg-out-mention", "본문 언급 ->2", true], ["lg-out-related", "관련 ->12", false], ["lg-in-mention", "언급됨 <-3", true]]);
    for (view, phone) in [(View::new(1440, 900), false), (View::new(390, 844).phone(), true)] {
        let name = if phone { "390px 폰" } else { "1440px" };
        let card = ".sheet.doc .card";
        let page = w.body(&format!("/item/7?{COND}"));
        let edit = w.body(&format!("/item/7/edit?{COND}"));
        let sent = Cell::new(0);
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/7" => Answer::html(&page, ""),
            "/item/7/edit" if r.navigation => Answer::html(&edit, ""),
            // 처음에 한 번 묻는 `/edit?probe=1`(고칠 수 있는 화면인가)은 저장이 아니다
            "/edit" => {
                sent.set(sent.get() + usize::from(r.param("probe").is_none()));
                Answer::json(200, &json!({"ok": true}))
            }
            "/seen" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.goto(&format!("http://engram.test/item/7?{COND}"));
        // 1440px 의 노트 틀은 정보 칸을 접어 둔다. 「정보」 로 편다(기기에 남아 편집기에서도 펴져 있다)
        if !phone {
            p.click(".rlt");
        }
        p.wait_shown(&format!("{card} details.lgrp"));
        let mut a = Asserts::default();
        let got = now(&mut p, card);
        a.eq(p.text(&format!("{card} h2 .c")), "17".to_owned(), "카드 머리의 수는 전체");
        a.eq(got["groups"].clone(), start.clone(), format!("종류와 방향별 묶음, 수, 긴 묶음만 접힘 {got}"));
        a.eq(got["rows"].as_array().map(Vec::len), Some(5), format!("접힌 묶음의 줄은 안 보인다 {got}"));
        a.eq((got["over"].clone(), got["wide"].clone()), (json!(0), json!(0)), format!("가로 넘침 없음 {got}"));
        // 좁히는 칸은 스크립트가 html 에 표시를 단 화면에서만 보인다(스크립트가 없으면 죽은 칸이 서지 않게)
        let seen = format!("document.querySelector('{card} input.lfind').checkVisibility()");
        let bare = p.eval(&format!(
            "(() => {{ const h = document.documentElement, on = {seen}; h.classList.remove('lf'); const off = {seen}; h.classList.add('lf'); return [on, off]; }})()"
        ));
        a.eq(bare, json!([true, false]), "좁히는 칸은 스크립트가 있을 때만");
        p.eval(&format!("document.querySelector('{card} input.lfind').scrollIntoView({{block: 'center'}})"));
        shot(&mut p, &format!("{}-1-folded", if phone { 390 } else { 1440 }));

        // 묶음 머리를 누르면 펴진다
        if phone {
            p.tap("#lg-out-related > summary")
        } else {
            p.click("#lg-out-related > summary")
        }
        let open = now(&mut p, card);
        a.eq(open["rows"].as_array().map(Vec::len), Some(17), format!("펴면 다 보인다 {open}"));
        a.eq((open["over"].clone(), open["wide"].clone()), (json!(0), json!(0)), format!("편 뒤 가로 넘침 없음 {open}"));
        if phone {
            p.tap("#lg-out-related > summary")
        } else {
            p.click("#lg-out-related > summary")
        }

        // 글자를 치면 맞는 줄만. 맞는 줄이 없는 묶음은 숨고, 접혀 있던 묶음은 펴진다. 쓰던 글로 치지 않는다
        p.fill(&format!("{card} input.lfind"), "노트 3");
        let got = now(&mut p, card);
        a.eq(got["groups"].clone(), json!([["lg-out-related", "관련 ->1/12", true]]), format!("맞는 묶음만, 수는 맞는 수/전체 {got}"));
        a.eq(got["rows"].clone(), json!(["관련 노트 3"]), format!("맞는 줄만 {got}"));
        a.eq((got["none"].clone(), got["dirty"].clone()), (json!(false), json!(false)), format!("쓰던 글이 아니다 {got}"));
        a.eq((got["over"].clone(), got["wide"].clone()), (json!(0), json!(0)), format!("좁힌 뒤 가로 넘침 없음 {got}"));
        shot(&mut p, &format!("{}-2-narrowed", if phone { 390 } else { 1440 }));
        p.fill(&format!("{card} input.lfind"), "tea");
        a.eq(now(&mut p, card)["rows"].clone(), json!(["Tea 블렌딩"]), "대소문자를 안 가린다");
        p.fill(&format!("{card} input.lfind"), "회의");
        let got = now(&mut p, card);
        a.eq(
            (got["groups"].clone(), got["rows"].clone()),
            (json!([["lg-in-mention", "언급됨 <-1/3", true]]), json!(["부른 노트 가"])),
            format!("부른 문맥에서도 찾는다 {got}"),
        );
        p.fill(&format!("{card} input.lfind"), "없는말");
        let got = now(&mut p, card);
        a.eq((got["groups"].clone(), got["none"].clone()), (json!([]), json!(true)), format!("맞는 것이 없으면 알림 {got}"));

        // Enter 는 아무것도 보내지 않고, 화면을 갈아 끼워도(1분 새로 고침) 친 글자와 좁힌 줄이 남는다
        p.fill(&format!("{card} input.lfind"), "노트 3");
        p.press("Enter");
        p.eval(&format!("document.querySelector('{card}').old = 1; void reload()"));
        p.wait_for(&format!("document.querySelector('{card}') && !document.querySelector('{card}').old"));
        let got = now(&mut p, card);
        a.eq(
            (got["value"].clone(), got["rows"].clone(), got["at"].clone()),
            (json!("노트 3"), json!(["관련 노트 3"]), json!("/item/7")),
            format!("갈아 끼운 뒤에도 좁혀 있다 {got}"),
        );
        // 칸을 비우면 치기 전 모양으로
        p.fill(&format!("{card} input.lfind"), "");
        let got = now(&mut p, card);
        a.eq((got["groups"].clone(), got["none"].clone()), (start.clone(), json!(false)), format!("비우면 처음 모양 {got}"));
        a.eq(sent.get(), 0, "아무것도 저장하지 않는다");

        // 편집기의 정보 칸도 같은 묶음이다. 넓은 화면에서만 본다(폰은 정보 칸이 접힌 시트다)
        if !phone {
            p.goto(&format!("http://engram.test/item/7/edit?{COND}"));
            let side = "form.ned .nlinks";
            p.wait_shown(&format!("{side} details.lgrp"));
            a.eq(now(&mut p, side)["groups"].clone(), start.clone(), "편집기 정보 칸의 묶음");
            p.fill(&format!("{side} input.lfind"), "노트 3");
            p.press("Enter");
            p.idle(300);
            let got = now(&mut p, side);
            a.eq(
                (got["rows"].clone(), got["at"].clone()),
                (json!(["관련 노트 3"]), json!("/item/7/edit")),
                format!("편집기에서 좁히기 {got}"),
            );
            a.eq((got["over"].clone(), got["wide"].clone()), (json!(0), json!(0)), format!("편집기 가로 넘침 없음 {got}"));
            a.eq(sent.get(), 0, "좁히는 칸의 Enter 는 저장을 보내지 않는다");
            shot(&mut p, "1440-3-editor");
        }
        a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, name);
    }
}
