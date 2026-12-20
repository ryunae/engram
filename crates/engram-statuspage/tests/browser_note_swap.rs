//! 본문만 바꿔 끼우기(2026-12-20, 노트 1-5). 2560px, 1440px, 1200px 와 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 넓은 화면의 노트 한 장 화면에서 목록 칸의 노트를 누르면 쪽을 옮기지 않는다: 본문·제목 줄·사는 곳·정보 칸만 바뀌고 주소가 바뀐다.
//! 목록 칸은 그대로고(같은 줄, 「더 보기」 로 받은 줄, 스크롤) 지금 줄 표시와 이 노트 번호가 든 링크만 바뀐다. 나무는 노트가 사는 가지 표시만 옮긴다.
//! 「목록」·「정보」 단추가 새 제목 줄에 다시 서고, 연 기록(/seen)이 새 노트로 남는다. 뒤로·앞으로도 쪽을 옮기지 않는다.
//! 받은 화면이 노트 화면이 아니거나 쓰던 글이 있으면 보통 링크처럼 간다. 폰은 목록 칸이 없어 달라지는 것이 없다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

/// 지금 화면. `kept` 는 [쪽을 옮기지 않았나, 목록 칸의 줄들이 그 요소 그대로인가]다(처음에 심어 둔 표시).
const NOW: &str = r#"(() => { const q = x => document.querySelector(x), n = x => document.querySelectorAll(x).length, s = q('.nlist');
  return { at: location.pathname + location.search, h1: q('.dochead h1')?.textContent ?? null, title: document.title,
    kept: [window.kept === 1, s?.querySelector('ul.log')?.kept === 1], one: [n('.dochead'), n('main > .sheet.doc'), n('.nlt'), n('.rlt'), n('.crumb'), n('.rail')],
    crumb: [...document.querySelectorAll('.crumb a')].map(a => a.textContent),
    here: q('.ntr [aria-current=page]')?.textContent ?? null, home: q('.ntr [aria-current=location]')?.textContent ?? null,
    homeSeen: !!q('.ntr [aria-current=location]')?.checkVisibility(),
    rows: n('.nlist ul.log > li'), out: n('.nlist li.out'), cur: [...(s?.querySelectorAll('a[aria-current]') ?? [])].map(a => a.textContent),
    more: s?.querySelector('p.more a')?.getAttribute('href') ?? null, sort: s?.querySelector('.nlh .nsort a[data-sort=title]')?.getAttribute('href') ?? null,
    y: scrollY, over: document.documentElement.scrollWidth - innerWidth }; })()"#;
const KEEP: &str = "window.kept = 1; document.querySelector('.nlist ul.log').kept = 1";

#[test]
fn list_click_swaps_only_the_note_body_on_wide_screens() {
    let note = |id: i64, title: &str| {
        with(
            &said(),
            json!({"id": id, "title": title, "body": format!("{title}의 본문\n\n## 재료\n\n- [ ] 닭"), "body_parts": 1, "body_part": 1,
                   "project_id": null, "tags": ["메모"]}),
        )
    };
    let shop = json!({"project_id": 5, "project": "가게",
                      "areas": [{"id": 21, "name": "부엌", "link_id": null, "via": "가게", "parent": {"id": 20, "name": "집"}}]});
    let tree = json!({"total": 993, "bot": 133, "pinned": 2, "loose": 812, "types": [],
                      "areas": [{"id": 20, "name": "집", "parent_id": null, "n": 5}, {"id": 21, "name": "부엌", "parent_id": 20, "n": 3}],
                      "projects": [{"id": 5, "name": "가게", "subkind": "project", "n": 2, "areas": [21]}],
                      "tags": [{"tag": "메모", "n": 3}], "today": []});
    // 프로젝트 「가게」의 목록은 120줄이고 노트 9 는 앞 50줄 밖(60번째)이다
    let rows = |from: i64, to: i64| {
        let rows: Vec<_> =
            (from..to).map(|i| note_row(if i == 59 { 9 } else { 200 + i }, &format!("가게 줄 {i}"), json!(["메모"]), "")).collect();
        with(&notes(), json!({"total": 120, "items": rows}))
    };
    let day = now_day();
    let narrowed = with(
        &notes(),
        json!({"total": 3, "items": [note_row(7, "첫 노트", json!(["메모"]), ""), note_row(8, "둘째 노트", json!(["메모"]), ""),
                                     note_row(99, "없는 노트", json!(["메모"]), "")]}),
    );
    let mine = json!({"created_by": "user"});
    let web = Web::with(
        board()
            .set(format!("/note_tree?day={day}"), tree.clone())
            .set(format!("/note_tree?day={day}&who=bot"), tree)
            .set("/items?kind=note&tag=%EB%A9%94%EB%AA%A8&not_by=user&limit=50", narrowed)
            .set("/items?kind=note&by=user&project=5&limit=50", rows(0, 50))
            .set("/items?kind=note&by=user&project=5&limit=100", rows(0, 100))
            // 노트 7 은 어디에도 없고(정리 안 됨), 노트 8 은 프로젝트 「가게」(집 > 부엌)에 산다. 둘 다 봇이 남겼다
            .set("/item?id=7", note(7, "첫 노트"))
            .set("/item?id=8", with(&note(8, "둘째 노트"), shop.clone()))
            .set("/item?id=9", with(&with(&note(9, "가게 노트"), shop.clone()), mine.clone()))
            .set("/item?id=200", with(&with(&note(200, "가게 줄 0"), shop), mine))
            .set("/links?id=7", json!({"out": [], "in": []}))
            .set("/links?id=8", json!({"out": [], "in": []}))
            .set("/links?id=9", json!({"out": [], "in": []}))
            .set("/links?id=200", json!({"out": [], "in": []})),
        Opts { owner: Some("user"), ..Opts::default() },
    );
    let cond = "in=tag%3A%EB%A9%94%EB%AA%A8&in=who%3Abot";
    let mut c = Checks::new("browser_note_swap.rs");
    let mut b = common::browser();
    for (width, phone) in [(2560, false), (1440, false), (1200, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        // 브라우저가 보낸 연 기록(/seen)과 문서 요청(쪽을 옮긴 횟수)
        let (seen, loads) = (RefCell::new(Vec::new()), RefCell::new(0));
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/seen" => {
                seen.borrow_mut().push(r.param("p").unwrap_or("").to_owned());
                Answer::Abort
            }
            x if x.starts_with("/item/") => {
                *loads.borrow_mut() += usize::from(r.navigation);
                Answer::html(&web.body(r.path()), "")
            }
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        p.goto(&format!("https://engram.test/item/7?{cond}"));
        p.wait_shown(".sheet.doc");
        if phone {
            // 폰은 목록 칸의 줄이 보이지 않는다(머리의 목록 이름 한 줄만 선다, 노트 1-7). 누를 줄이 없으니 달라지는 것이 없다
            a.eq((p.visible(".nlist ul.log"), p.eval(NOW)["over"].clone()), (false, json!(0)), "폰은 그대로");
            a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
            drop(p);
            a.check(&mut c, format!("{width}: 본문만 바꿔 끼우기"));
            continue;
        }
        p.wait_for("document.querySelector('.dochead .nlt')");
        p.eval(KEEP);
        let first = p.eval(NOW);
        a.eq(
            (first["here"].clone(), first["home"].clone(), first["cur"].clone(), first["crumb"].clone()),
            (json!("메모3"), json!("정리 안 됨812"), json!(["첫 노트"]), json!(["정리 안 됨"])),
            format!("처음 {first}"),
        );

        // 목록 칸의 다른 노트를 누르면 쪽을 옮기지 않고 본문만 바뀐다. 주소와 탭 제목이 바뀌고 연 기록이 남는다
        seen.borrow_mut().clear();
        p.eval("scrollTo(0, 40)");
        p.click(".nlist ul.log a[href^='/item/8?']");
        p.wait_for("document.querySelector('.dochead h1')?.textContent === '둘째 노트'");
        let got = p.eval(NOW);
        a.eq(
            (got["at"].clone(), got["kept"].clone(), got["cur"].clone(), got["rows"].clone(), got["y"].clone(), got["over"].clone()),
            (json!(format!("/item/8?{cond}")), json!([true, true]), json!(["둘째 노트"]), json!(3), json!(0), json!(0)),
            format!("쪽은 그대로, 본문만 {got}"),
        );
        a.ok(got["title"].as_str().is_some_and(|t| t.starts_with("둘째 노트")), format!("탭 제목 {got}"));
        a.eq(
            (*loads.borrow(), seen.borrow().clone()),
            (1, vec!["%2Fitem%2F8".to_owned()]),
            "문서는 처음 한 번만 받고, 연 기록은 새 노트로",
        );
        // 제목 줄·본문·정보 칸은 하나씩이고 「목록」·「정보」 단추가 새 제목 줄에 다시 선다. 사는 곳과 나무의 사는 가지가 새 노트의 것이다
        a.eq(
            (got["one"].clone(), got["crumb"].clone(), got["here"].clone(), got["home"].clone(), got["homeSeen"].clone()),
            (json!([1, 1, 1, 1, 1, 1]), json!(["집", "부엌", "가게"]), json!("메모3"), json!("가게2"), json!(true)),
            format!("새 본문에 다시 건 것 {got}"),
        );
        a.ok(p.text(".sheet.doc").contains("둘째 노트의 본문") && !p.text("main").contains("첫 노트의 본문"), "옛 본문은 남지 않는다");
        // 바꿔 끼운 본문에서도 단추가 먹는다: 「정보」 로 정보 칸을 접고 편다
        let rail = p.visible(".rail");
        p.click(".dochead .rlt");
        a.eq((p.visible(".rail"), p.eval(NOW)["over"].clone()), (!rail, json!(0)), "바꿔 끼운 뒤 「정보」 단추");
        p.click(".dochead .rlt");

        // 뒤로·앞으로도 쪽을 옮기지 않는다
        p.eval("history.back()");
        p.wait_for("document.querySelector('.dochead h1')?.textContent === '첫 노트'");
        let back = p.eval(NOW);
        a.eq(
            (back["at"].clone(), back["kept"].clone(), back["cur"].clone(), back["home"].clone(), back["crumb"].clone()),
            (json!(format!("/item/7?{cond}")), json!([true, true]), json!(["첫 노트"]), json!("정리 안 됨812"), json!(["정리 안 됨"])),
            format!("뒤로 {back}"),
        );
        p.eval("history.forward()");
        p.wait_for("document.querySelector('.dochead h1')?.textContent === '둘째 노트'");
        a.eq(p.eval(NOW)["kept"].clone(), json!([true, true]), "앞으로");

        // 받은 화면이 노트 화면이 아니면(지워진 노트) 보통 링크처럼 그 주소로 간다
        p.click(".nlist ul.log a[href^='/item/99?']");
        p.wait_for("location.pathname === '/item/99' && window.kept !== 1");
        a.eq(*loads.borrow(), 2, "못 바꿔 끼우면 쪽을 옮긴다");

        // 쓰던 글이 있으면 끼어들지 않는다(보통 링크로 간다)
        p.goto(&format!("https://engram.test/item/7?{cond}"));
        p.wait_for("document.querySelector('.dochead .nlt')");
        p.eval(KEEP);
        p.eval("document.querySelector('nav .nfind input').value = '쓰던 글'");
        p.click(".nlist ul.log a[href^='/item/8?']");
        p.wait_for("location.pathname === '/item/8' && window.kept !== 1");

        // 사는 곳의 목록(주소에 in 없음): 노트 9 는 읽은 50줄 밖이라 목록 끝에 따로 서 있다. 「더 보기」 로 100줄을 받은 뒤 다른 노트를 눌러도
        // 받은 줄이 그대로고, 이 노트 번호가 든 링크(더 보기, 정렬)는 새 노트 번호로 바뀐다
        p.goto("https://engram.test/item/9");
        p.wait_shown(".nlist ul.log li.out");
        p.eval(KEEP);
        p.click(".nlist ul.log a[href^='/item/200?']");
        p.wait_for("document.querySelector('.dochead h1')?.textContent === '가게 줄 0'");
        let got = p.eval(NOW);
        a.eq(
            (got["at"].clone(), got["kept"].clone(), got["rows"].clone(), got["out"].clone(), got["cur"].clone(), got["home"].clone()),
            (json!("/item/200?in=project%3A5"), json!([true, true]), json!(50), json!(0), json!(["가게 줄 0"]), json!(null)),
            format!("따로 섰던 옛 노트는 빠진다 {got}"),
        );
        a.eq(
            (got["more"].clone(), got["sort"].clone(), got["here"].clone()),
            (json!("/item/200?in=project%3A5&in=n%3A100"), json!("/item/200?in=sort%3Atitle&in=project%3A5"), json!("가게2")),
            format!("목록 칸의 링크는 새 노트 번호로 {got}"),
        );
        p.click(".nlist p.more a");
        p.wait_for("document.querySelectorAll('.nlist ul.log > li').length === 100");
        let y = p.eval("(() => { const s = document.querySelector('.nlist'); s.scrollTop = 2500; return s.scrollTop; })()");
        p.click(".nlist ul.log a[href^='/item/9?']");
        p.wait_for("document.querySelector('.dochead h1')?.textContent === '가게 노트'");
        let got = p.eval(NOW);
        a.eq(
            (
                got["kept"].clone(),
                got["rows"].clone(),
                got["cur"].clone(),
                p.eval("document.querySelector('.nlist').scrollTop"),
                got["over"].clone(),
            ),
            (json!([true, true]), json!(100), json!(["가게 줄 59"]), y, json!(0)),
            format!("더 받은 줄과 목록 스크롤은 그대로 {got}"),
        );
        // 처음 주소(/item/9, 50줄)로 돌아가면 줄에 없는 그 노트가 다시 목록 끝에 선다
        p.goto("https://engram.test/item/9");
        p.wait_shown(".nlist ul.log li.out");
        p.click(".nlist ul.log a[href^='/item/200?']");
        p.wait_for("document.querySelector('.dochead h1')?.textContent === '가게 줄 0'");
        p.eval("history.back()");
        p.wait_for("document.querySelector('.dochead h1')?.textContent === '가게 노트'");
        let got = p.eval(NOW);
        a.eq(
            (got["at"].clone(), got["rows"].clone(), got["out"].clone(), got["cur"].clone()),
            (json!("/item/9"), json!(51), json!(1), json!(["가게 노트"])),
            format!("뒤로 가면 따로 서는 줄이 돌아온다 {got}"),
        );
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, format!("{width}: 본문만 바꿔 끼우기"));
    }
}
