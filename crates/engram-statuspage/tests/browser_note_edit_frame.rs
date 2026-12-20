//! 가운데 칸에서 편집(2026-12-20, 노트 4-1). 2560px, 1440px, 1200px 와 820px 태블릿, 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 넓은 화면(1200px~)의 편집기(/item/<id>/edit, /notes/new)는 딴 화면이 아니라 노트 화면과 같은 틀(메뉴 | 나무 | 목록 | 편집기)의 가운데 칸이다.
//! 노트 화면의 「편집기」 는 그 화면의 목록 조건(in=)을 들고 가서 같은 목록이 서고, 「노트」 로 나오면 그 조건의 노트 화면으로 돌아온다(나올 때 저장한다, 노트 4-2).
//! 「글만 보기」 단추와 ⌘\ 는 왼쪽(메뉴, 나무, 목록)과 오른쪽(정보 칸)을 같이 접어 글 칸만 남기고 기기에 남는다. 그때도 「정보」 로 정보 칸만 편다.
//! 쓰던 글은 예전 자리(주소의 경로)에 남고, 쓰던 글이 있으면 j 로 줄을 옮기지 않는다. 글 칸 안의 j 는 글자다.
//! 1200px 아래는 예전처럼 편집기가 화면을 다 쓴다(단추 없음). 아래 탭 「노트」 가 돌아갈 단계(nstep)는 편집기를 기억하지 않는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `NOTE_EDIT_FRAME_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTE_EDIT_FRAME_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

/// 지금 화면의 칸들. 폭 0 은 안 보이는 것이다. `form` 은 편집기 상자 [왼쪽, 위, 오른쪽, 아래].
const NOW: &str = r#"(() => { const q = x => document.querySelector(x), w = x => Math.round(q(x)?.getBoundingClientRect().width ?? 0),
    b = q('form.ned').getBoundingClientRect(), foc = q('form.ned .nfoc');
  return { at: location.pathname + location.search, nav: w('body > nav'), tree: w('main > details.ntree'), list: w('main > aside.nlist'),
    form: [b.left, b.top, b.right, b.bottom].map(Math.round), side: w('form.ned .nside'), focus: document.body.classList.contains('nfocus'),
    foc: foc ? [foc.getBoundingClientRect().width > 0, foc.getAttribute('aria-pressed')] : null,
    name: q('.nlist .nall')?.firstChild?.textContent ?? null, cur: [...document.querySelectorAll('.nlist a[aria-current]')].map(a => a.textContent),
    back: q('form.ned .nback').getAttribute('href'), sort: q('.nlist .nsort a[data-sort=title]')?.getAttribute('href') ?? null,
    kept: [localStorage.getItem('nfocus'), localStorage.getItem('nside')],
    over: document.documentElement.scrollWidth - innerWidth, tall: document.documentElement.scrollHeight - innerHeight, vw: innerWidth, vh: innerHeight }; })()"#;

fn tree() -> Value {
    json!({"total": 993, "bot": 133, "pinned": 2, "loose": 812, "types": [], "areas": [], "projects": [],
           "tags": [{"tag": "메모", "n": 2}], "today": []})
}

fn note(id: i64, title: &str) -> Value {
    with(
        &said(),
        json!({"id": id, "title": title, "body": format!("{title}의 본문\n\n## 재료\n\n닭"), "body_parts": 1, "body_part": 1,
               "project_id": null, "tags": ["메모"], "version": 3}),
    )
}

fn web() -> Web {
    let day = now_day();
    let narrowed = with(
        &notes(),
        json!({"total": 2, "items": [note_row(7, "첫 노트", json!(["메모"]), ""), note_row(8, "둘째 노트", json!(["메모"]), "")]}),
    );
    Web::with(
        board()
            .set(format!("/note_tree?day={day}"), tree())
            .set(format!("/note_tree?day={day}&who=bot"), tree())
            .set("/items?kind=note&tag=%EB%A9%94%EB%AA%A8&not_by=user&limit=50", narrowed)
            .set("/shares?item=7", json!([]))
            .set("/item?id=7", note(7, "첫 노트"))
            .set("/item?id=8", note(8, "둘째 노트"))
            .set("/links?id=7", json!({"out": [], "in": []}))
            .set("/links?id=8", json!({"out": [], "in": []})),
        Opts { owner: Some("user"), ..Opts::default() },
    )
}

const COND: &str = "in=tag%3A%EB%A9%94%EB%AA%A8&in=who%3Abot";

#[test]
fn editor_opens_in_the_middle_column_of_the_note_frame() {
    let web = web();
    let mut c = Checks::new("browser_note_edit_frame.rs");
    let mut b = common::browser();
    for (width, wide) in [(2560, true), (1440, true), (1200, true), (820, false), (390, false)] {
        let view = if wide { View::new(width, 900) } else { View::new(width, 844).phone() };
        let (sent, loads): (RefCell<Vec<Value>>, _) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            x if x.starts_with("/item/") || x == "/notes/new" => {
                if r.navigation {
                    loads.borrow_mut().push(r.path().to_owned());
                }
                Answer::html(&web.body(r.path()), "")
            }
            "/edit" if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true, "item": {"id": 7, "version": 4}}))
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        let (view_at, edit_at) = (format!("/item/7?{COND}"), format!("/item/7/edit?{COND}"));

        // 노트 화면의 「편집기」 는 그 화면의 목록 조건을 들고 간다
        p.goto(&format!("https://engram.test{view_at}"));
        p.wait_shown(".dochead a.nedit");
        p.wait_for("document.querySelector('.dochead a.nedit').search !== ''");
        p.click(".dochead a.nedit");
        p.wait_shown("form.ned .ntools .pvb");
        let got = p.eval(NOW);
        a.eq(
            (got["at"].clone(), got["back"].clone(), got["over"].clone(), got["tall"].clone()),
            (json!(edit_at), json!(view_at), json!(0), json!(0)),
            format!("조건을 들고 편집기로, 넘침 없음 {got}"),
        );
        a.eq(p.eval("sessionStorage.getItem('nstep')"), json!(view_at), "아래 탭 「노트」 가 돌아갈 단계는 편집기가 아니라 보던 노트다");

        shot(&mut p, &format!("{width}-편집기"));
        if !wide {
            // 1200px 아래: 예전처럼 편집기가 화면을 다 쓴다. 메뉴, 나무, 목록, 「글만 보기」 단추가 없다
            a.eq(
                (
                    got["nav"].clone(),
                    got["tree"].clone(),
                    got["list"].clone(),
                    got["form"].clone(),
                    got["foc"][0].clone(),
                    got["focus"].clone(),
                ),
                (json!(0), json!(0), json!(0), json!([0, 0, got["vw"], got["vh"]]), json!(false), json!(false)),
                format!("좁은 화면은 편집기만 {got}"),
            );
            a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
            drop(p);
            a.check(&mut c, format!("{width}: 가운데 칸에서 편집"));
            continue;
        }

        // 넓은 화면: 메뉴 | 나무 | 목록 | 편집기. 목록은 노트 화면에서 보던 그 목록이고 지금 노트의 줄이 표시된다
        // 정보 칸은 1600px 아래에서 접혀 있다(손으로 접거나 편 적이 없는 기기)
        let left = 64 + 220 + 300;
        a.eq(
            (got["nav"].clone(), got["tree"].clone(), got["list"].clone(), got["form"].clone()),
            (json!(64), json!(220), json!(300), json!([left, 0, width, 900])),
            format!("틀 안의 가운데 칸 {got}"),
        );
        a.eq(
            (got["name"].clone(), got["cur"].clone(), got["sort"].clone(), got["side"].clone(), got["foc"].clone(), got["focus"].clone()),
            (
                json!("메모"),
                json!(["첫 노트"]),
                json!("/item/7/edit?in=tag%3A%EB%A9%94%EB%AA%A8&in=sort%3Atitle&in=who%3Abot"),
                json!(if width >= 1600 { 280 } else { 0 }),
                json!([true, "false"]),
                json!(false),
            ),
            format!("같은 목록, 정렬은 편집기에 머문다, 「글만 보기」 단추 {got}"),
        );

        // ⌘\ : 양쪽을 접어 글 칸만 남긴다. 기기에 남아 다시 열어도 그대로다
        p.press("Meta+\\");
        let got = p.eval(NOW);
        a.eq(
            (got["nav"].clone(), got["tree"].clone(), got["list"].clone(), got["side"].clone(), got["form"].clone()),
            (json!(0), json!(0), json!(0), json!(0), json!([0, 0, width, 900])),
            format!("⌘\\ 는 글만 보기 {got}"),
        );
        a.eq(
            (got["focus"].clone(), got["foc"].clone(), got["kept"].clone(), got["over"].clone(), got["tall"].clone()),
            (json!(true), json!([true, "true"]), json!(["1", null]), json!(0), json!(0)),
            format!("켠 것이 기기에 남는다(정보 칸 기억은 안 건드린다) {got}"),
        );
        shot(&mut p, &format!("{width}-글만"));
        p.goto(&format!("https://engram.test{edit_at}"));
        p.wait_shown("form.ned .ntools .pvb");
        let got = p.eval(NOW);
        a.eq(
            (got["focus"].clone(), got["nav"].clone(), got["form"].clone()),
            (json!(true), json!(0), json!([0, 0, width, 900])),
            format!("다시 열어도 글만 {got}"),
        );
        // 글만 볼 때도 「정보」 는 정보 칸만 편다
        p.click("form.ned .ninfo");
        let got = p.eval(NOW);
        a.eq(
            (got["side"].clone(), got["tree"].clone(), got["over"].clone()),
            (json!(280), json!(0), json!(0)),
            format!("글만 보기 + 정보 칸 {got}"),
        );
        // 「글만 보기」 단추로 끈다. 방금 편 정보 칸은 기억대로 펴져 있다
        p.click("form.ned .nfoc");
        let got = p.eval(NOW);
        a.eq(
            (got["nav"].clone(), got["tree"].clone(), got["list"].clone(), got["side"].clone(), got["form"].clone()),
            (json!(64), json!(220), json!(300), json!(280), json!([left, 0, width, 900])),
            format!("단추로 끄면 틀이 돌아온다 {got}"),
        );
        a.eq(
            (got["kept"].clone(), got["over"].clone(), got["tall"].clone()),
            (json!(["0", "1"]), json!(0), json!(0)),
            format!("끈 것도 남는다 {got}"),
        );
        shot(&mut p, &format!("{width}-정보"));

        // 글 칸의 j 는 글자다. 쓰던 글은 예전 자리(경로)에 남는다
        p.click("form.ned textarea");
        p.type_text("j 덧붙임");
        p.wait_for("localStorage.getItem('engram:draft:note:/item/7/edit') !== null");
        a.ok(p.value("form.ned textarea").ends_with("닭j 덧붙임"), "글 칸에서는 키를 가로채지 않는다");
        // 쓰던 글이 있으면 글 칸 밖에서 j 를 눌러도 줄을 옮기지 않는다(쪽을 옮기면 화면에서 그 글이 사라진다)
        let before = loads.borrow().len();
        p.eval("document.activeElement.blur()");
        p.press("j");
        p.idle(300);
        a.eq(
            (p.eval("location.pathname + location.search"), loads.borrow().len()),
            (json!(edit_at), before),
            "쓰던 글이 있으면 j 로 옮기지 않는다",
        );

        // 「노트」 로 나오면 저장하고 그 조건의 노트 화면으로 돌아온다(같은 목록이 선다)
        p.click("form.ned .nback");
        p.wait_shown(".dochead a.nedit");
        a.eq(
            (
                p.eval("location.pathname + location.search"),
                json!([sent.borrow()[0]["op"], sent.borrow()[0]["id"], sent.borrow()[0]["version"]]),
            ),
            (json!(view_at), json!(["iset", 7, 3])),
            format!("저장하고 보던 목록의 노트 화면으로 {:?}", sent.borrow()),
        );
        a.eq(p.eval("localStorage.getItem('engram:draft:note:/item/7/edit')"), json!(null), "저장하면 쓰던 글을 지운다");

        // 쓰던 글이 없는 편집기에서는 글 칸 밖의 j 가 목록의 다음 노트로 간다(노트 화면)
        p.goto(&format!("https://engram.test{edit_at}"));
        p.wait_shown("form.ned .ntools .pvb");
        p.eval("document.activeElement.blur()");
        p.press("j");
        p.wait_for("location.pathname === '/item/8'");
        a.eq(p.eval("location.search"), json!(format!("?{COND}")), "j 는 같은 목록의 다음 노트로");
        // 본문만 바꿔 끼운 노트(노트 1-5)의 「편집기」 도 그 노트와 조건을 가리킨다
        p.wait_for("document.querySelector('.dochead .nlt')");
        p.click(".nlist ul.log a[href^='/item/7?']");
        p.wait_for("document.querySelector('.dochead h1')?.textContent === '첫 노트'");
        a.eq(p.attr(".dochead a.nedit", "href"), Some(edit_at.clone()), "바꿔 끼운 뒤의 「편집기」 링크");

        // 「목록」 으로 목록 칸을 접어 둔 기기는 편집기에서도 나무 옆이 바로 편집기다
        p.click(".dochead .nlt");
        p.click(".dochead a.nedit");
        p.wait_shown("form.ned .ntools .pvb");
        let got = p.eval(NOW);
        a.eq(
            (got["nav"].clone(), got["tree"].clone(), got["list"].clone(), got["form"].clone(), got["over"].clone(), got["tall"].clone()),
            (json!(64), json!(220), json!(0), json!([64 + 220, 0, width, 900]), json!(0), json!(0)),
            format!("목록 칸을 접은 기기 {got}"),
        );
        p.eval("localStorage.removeItem('nlist')");

        // 새 노트 편집기도 같은 틀이다. 목록은 기본 목록이고 정렬은 그 화면에 머문다
        p.goto("https://engram.test/notes/new");
        p.wait_shown("form.ned .ntools .pvb");
        let got = p.eval(NOW);
        a.eq(
            (got["nav"].clone(), got["tree"].clone(), got["list"].clone(), got["form"].clone(), got["over"].clone(), got["tall"].clone()),
            (json!(64), json!(220), json!(300), json!([left, 0, width, 900]), json!(0), json!(0)),
            format!("새 노트도 가운데 칸 {got}"),
        );
        a.eq(
            (got["name"].clone(), got["cur"].clone(), got["back"].clone()),
            (json!("전체"), json!([]), json!("/notes")),
            format!("새 노트 옆의 목록 {got}"),
        );
        a.ok(got["sort"].as_str().is_some_and(|s| s.starts_with("/notes/new?in=")), format!("정렬은 새 노트 화면에 머문다 {got}"));
        shot(&mut p, &format!("{width}-새노트"));
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, format!("{width}: 가운데 칸에서 편집"));
    }
}

/// 장애 띠가 떠 있을 때(운영에서는 자주 그렇다): 띠는 편집기 칸 위에만 서고 나무와 목록은 화면 맨 위부터 그대로다.
#[test]
fn alarm_strip_sits_above_the_editor_column() {
    let web = web();
    let state = web.opens().parent().unwrap().to_owned();
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("incidents.tsv"), "2026-10-27T09:00:00+09:00\tbackup\tfail\t백업 실패 rc=1\n").unwrap();
    let editor = web.body(&format!("/item/7/edit?{COND}"));
    let mut c = Checks::new("browser_note_edit_frame.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1440, 900), |r: &Req| match r.pathname() {
        "/item/7/edit" => Answer::html(&editor, ""),
        _ => Answer::Abort,
    });
    let mut a = Asserts::default();
    p.goto(&format!("https://engram.test/item/7/edit?{COND}"));
    p.wait_shown("form.ned .ntools .pvb");
    let got = p.eval(
        r#"(() => { const r = x => document.querySelector(x).getBoundingClientRect(), s = r('a.alarm'), f = r('form.ned');
  return {in: s.left >= f.left && s.right <= innerWidth, above: s.bottom <= f.top, tree: r('main > details.ntree').top, list: r('main > aside.nlist').top,
    left: Math.round(f.left), over: document.documentElement.scrollWidth - innerWidth}; })()"#,
    );
    a.eq(got.clone(), json!({"in": true, "above": true, "tree": 0, "list": 0, "left": 584, "over": 0}), format!("띠는 편집기 칸 위 {got}"));
    shot(&mut p, "1440-장애띠");
    drop(p);
    a.check(&mut c, "1440: 장애 띠와 편집기");
}
