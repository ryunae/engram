//! 폰 세 단계(2026-12-20, 노트 1-7). 좁은 화면(1200px 아래)에서 노트는 나무 -> 목록 -> 노트로 들어간다. 390px 폰과 820px 태블릿에서 본다.
//! 아래 탭 「노트」 는 나무로 간다(`/notes#ntree`). 나무에는 제목, 찾기 칸, 나무만 보이고 가지를 누르면 그 목록이 열린다.
//! 목록 위 「< 목록 이름 수」 는 쪽을 옮기지 않고 나무로 돌아간다. 노트를 열면 위에 「< 목록 이름 수」 가 서고 누르면 그 목록이다.
//! 다른 화면에 갔다가 「노트」 탭을 누르면 마지막에 보던 단계로 돌아오고, 노트 안에서 누르면 나무다.
//! 한 줄 남기기 칸은 접혀 있고 머리 줄 오른쪽의 [+] 가 찾기 칸 아래에 편다. [+] 는 나무·목록의 줄(수·날짜)을 가리지 않는다. 남긴 뒤 화면을 갈아 끼워도 보던 단계 그대로다.
//! 노트에서 「< 목록 이름」 으로 돌아오면 보던 스크롤과 「더 보기」 로 받은 줄이 그대로고, 목록에서 나무로 가면 탭으로 들어올 때처럼 맨 위다.
//! 어느 단계에서도 가로 넘침이 없다. 넓은 화면(1440px)은 주소에 `#ntree` 가 붙어도 예전 그대로다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, json};

/// `NOTES_STEPS_SHOTS=<폴더>` 를 주면 화면을 PNG 로 남긴다(눈으로 볼 때만).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTES_STEPS_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

/// 지금 보이는 것. `first` 는 첫 노트 줄이 화면 높이의 어디에서 시작하는가(안 보이면 null).
const SEEN: &str = r#"(() => { const q = x => document.querySelector(x), on = x => !!q(x)?.checkVisibility(), li = q('main ul.log > li');
  return { tree: on('main > details.ntree .ntr'), head: on('main > .head'), find: on('form[action="/notes"] input[type=search]'), bar: on('.nbar'),
    list: on('main ul.log > li'), up: on('main > .nup') ? q('main > .nup').textContent : null, line: on('form.note[data-line]'), plus: on('.nplus'),
    first: li?.checkVisibility() ? Math.round(100 * li.getBoundingClientRect().top / innerHeight) / 100 : null,
    step: document.body.classList.contains('nt1'), at: location.pathname + location.search + location.hash,
    over: document.documentElement.scrollWidth - innerWidth }; })()"#;

/// [+] 단추의 자리. `line` 은 단추가 선 머리 줄(나무 단계는 제목, 목록 단계는 「< 목록 이름」)과 세로로 겹치는가,
/// `hits` 는 단추가 덮은 줄 수(나무의 가지, 목록의 노트), `fixed` 는 화면에 떠 있는가, `right` 는 찾기 칸의 오른쪽 끝에 맞춰 섰는가,
/// `top` 은 단추 한가운데를 눌렀을 때 단추가 맞는가.
const PLUS: &str = r#"(() => { const b = document.querySelector('.nplus'), r = b.getBoundingClientRect(), on = x => x?.checkVisibility(),
    h = [document.querySelector('main > .nup'), document.querySelector('main > .head')].find(on)?.getBoundingClientRect(),
    rows = [...document.querySelectorAll('.ntr .tl, main ul.log > li')].filter(on).map(x => x.getBoundingClientRect());
  return { line: !!h && r.top < h.bottom && r.bottom > h.top, hits: rows.filter(x => x.top < r.bottom && x.bottom > r.top && x.left < r.right && x.right > r.left).length,
    fixed: getComputedStyle(b).position === 'fixed', size: r.width >= 44 && r.height >= 44, right: Math.abs(document.querySelector('form[action="/notes"] input[type=search]').getBoundingClientRect().right - r.right) <= 1,
    top: document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)?.closest('.nplus') === b }; })()"#;

#[test]
fn phone_goes_tree_then_list_then_note() {
    let list = |title: &str| {
        with(
            &notes(),
            json!({"total": 1, "tags": [{"tag": "메모", "n": 60}], "items": [note_row(7, title, json!(["메모"]), "본문 첫 줄")]}),
        )
    };
    let long = "이름이 아주 길어서 한 줄을 넘치게 할 만한 영역 이름이 여기까지 이어지고도 더 이어진다";
    let tree = json!({
        "total": 993, "bot": 133, "pinned": 2, "loose": 812,
        "areas": [{"id": 21, "name": "부엌", "parent_id": 20, "n": 24}, {"id": 20, "name": "집", "parent_id": null, "n": 124},
                  {"id": 30, "name": long, "parent_id": null, "n": 125}],
        "projects": [{"id": 11, "name": "요리", "subkind": "project", "n": 111, "areas": [20]}],
        "types": [{"name": "레시피", "n": 111}],
        "tags": [{"tag": "메모", "n": 60}, {"tag": "요리", "n": 3}],
        "today": []
    });
    let note = with(
        &said(),
        json!({"id": 7, "title": "집 노트", "body": "본문", "body_parts": 1, "body_part": 1, "project_id": null, "tags": ["메모"], "created_by": "user",
               "areas": [{"id": 20, "name": "집", "link_id": 1, "via": null, "parent": null}]}),
    );
    let web = Web::with(
        board()
            .set("/items?kind=note&by=user&limit=50", list("내가 쓴 노트"))
            .set("/items?kind=note&by=user&area=20&limit=50", list("집 노트"))
            .set("/items?kind=note&by=user&area=30&limit=50", list("긴 영역 노트"))
            .set(format!("/note_tree?day={}", now_day()), tree)
            .set("/item?id=7", note)
            .set("/links?id=7", json!({"out": [], "in": []})),
        Opts { owner: Some("user"), ..Opts::default() },
    );
    let mut c = Checks::new("browser_notes_steps.rs");
    let mut b = common::browser();
    for (width, height) in [(390, 844), (820, 1180)] {
        let (loads, posts) = (RefCell::new(0), RefCell::new(Vec::new()));
        let mut p = b.page(View::new(width, height).phone(), |r: &Req| match r.pathname() {
            "/notes" | "/item/7" | "/tabs" if r.method == "GET" => {
                *loads.borrow_mut() += usize::from(r.navigation);
                Answer::html(&web.body(r.path()), "")
            }
            _ if r.method != "GET" => {
                posts.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true, "id": 900}))
            }
            _ => Answer::Abort,
        });
        let tab = ".tabs > a[href='/notes']";
        let mut a = Asserts::default();

        // 1 나무: 다른 화면에서 「노트」 탭을 처음 누르면 나무다. 제목, 찾기 칸, 나무, [+] 만 보인다
        p.goto("https://engram.test/tabs");
        p.wait_shown(tab);
        p.tap(tab);
        p.wait_for("location.pathname === '/notes' && document.body.classList.contains('nt1')");
        p.wait_shown("main > details.ntree .ntr");
        a.eq(
            p.eval(SEEN),
            json!({"tree": true, "head": true, "find": true, "bar": false, "list": false, "up": null, "line": false, "plus": true, "first": null,
                   "step": true, "at": "/notes#ntree", "over": 0}),
            "나무 단계",
        );
        let rows = p.eval(
            "(() => { const xs = [...document.querySelectorAll('.ntr .tl')].filter(x => x.checkVisibility()).map(x => x.getBoundingClientRect()); \
              return [xs.length, xs.every(r => r.height >= 44 && r.left >= 0 && r.right <= innerWidth)]; })()",
        );
        // 전체·고정·오늘·최근, 영역 둘, 태그·틀, 정리 안 됨·봇이 쓴 글
        a.eq(rows, json!([10, true]), "나무 줄은 손가락 높이이고 화면 안에 있다");
        a.ok(p.rect("form[action='/notes']").y < p.rect("main > details.ntree").y, "찾기 칸이 나무 위");
        let plus = json!({"line": true, "hits": 0, "fixed": false, "size": true, "right": true, "top": true});
        a.eq(p.eval(PLUS), plus.clone(), "나무 단계의 [+] 는 제목 줄 오른쪽에 있고 가지를 가리지 않는다");
        shot(&mut p, &format!("{width}-1-tree"));

        // 2 목록: 가지를 누르면 그 목록이다. 제목 대신 「< 목록 이름 수」 가 서고 한 줄 남기기 칸은 접혀 있다. 첫 노트가 화면 위쪽에서 시작한다
        p.tap(".ntr a.tl[href='/notes?area=20']");
        p.wait_for("location.search === '?area=20'");
        p.wait_shown("main ul.log > li");
        let got = p.eval(SEEN);
        a.eq(
            with(&got, json!({"first": null})),
            json!({"tree": false, "head": false, "find": true, "bar": true, "list": true, "up": "집1", "line": false, "plus": true, "first": null,
                   "step": false, "at": "/notes?area=20", "over": 0}),
            "목록 단계",
        );
        a.ok(got["first"].as_f64().is_some_and(|y| y <= 0.35), format!("첫 노트가 화면 높이의 {} 지점", got["first"]));
        a.ok(p.rect("main > .nup").h >= 44.0, "돌아가는 줄은 손가락 높이");
        a.eq(p.eval(PLUS), plus.clone(), "목록 단계의 [+] 는 「< 목록 이름」 줄 오른쪽에 있고 노트 줄을 가리지 않는다");
        shot(&mut p, &format!("{width}-2-list"));

        // 「< 목록 이름」: 쪽을 옮기지 않고 나무로 돌아간다. 나무는 보던 가지를 표시한다. 뒤로 가면 다시 목록이다
        let before = *loads.borrow();
        p.tap("main > .nup");
        p.wait_for("document.body.classList.contains('nt1')");
        let got = p.eval(SEEN);
        a.eq(
            (got["tree"].clone(), got["list"].clone(), got["at"].clone(), got["over"].clone(), *loads.borrow() - before),
            (json!(true), json!(false), json!("/notes?area=20#ntree"), json!(0), 0),
            format!("목록에서 나무로 {got}"),
        );
        a.eq(p.eval("document.querySelector('.ntr [aria-current=page]')?.textContent"), json!("집124"), "보던 가지 표시");
        p.eval("history.back()");
        p.wait_for("!document.body.classList.contains('nt1')");
        a.eq(p.eval(SEEN)["list"].clone(), json!(true), "뒤로 가면 목록");

        // 긴 목록 이름은 줄 안에서 잘린다
        p.goto("https://engram.test/notes?area=30");
        p.wait_shown("main > .nup");
        a.eq((p.eval(SEEN)["over"].clone(), p.rect("main > .nup").h < 60.0), (json!(0), true), "긴 이름도 한 줄");
        let (name, plus_at) = (p.rect("main > .nup"), p.rect(".nplus"));
        a.ok(name.x + name.w <= plus_at.x, "긴 이름은 [+] 앞에서 잘린다");
        shot(&mut p, &format!("{width}-2-long"));

        // 3 노트: 목록에서 노트를 열면 위에 「< 목록 이름 수」 가 서고 그 아래가 제목이다. 나무와 목록의 줄은 보이지 않는다.
        // 그 목록이 노트가 사는 곳이고 사는 곳이 한 칸이면(여기서는 「집」) 같은 말이라 빵부스러기는 숨는다
        p.goto("https://engram.test/notes?area=20");
        p.wait_shown("main ul.log > li a[href^='/item/']");
        p.tap("main ul.log > li a[href^='/item/']");
        p.wait_for("location.pathname === '/item/7'");
        p.wait_shown(".nlist .nall");
        let got = p.eval(
            r#"(() => { const q = x => document.querySelector(x), on = x => !!q(x)?.checkVisibility(), y = x => q(x).getBoundingClientRect().top;
              return { back: [q('.nlist .nall').textContent, q('.nlist .nall').getAttribute('href'), q('.nlist .nall').getBoundingClientRect().height >= 44],
                tree: on('main > details.ntree'), rows: on('.nlist ul.log'), picks: on('.nlist .nsort'), crumb: on('.crumb'), order: y('.nlist .nall') < y('.dochead'),
                at: location.pathname + location.search, over: document.documentElement.scrollWidth - innerWidth }; })()"#,
        );
        a.eq(
            got,
            json!({"back": ["집1", "/notes?area=20", true], "tree": false, "rows": false, "picks": false, "crumb": false, "order": true,
                   "at": "/item/7?in=area%3A20", "over": 0}),
            "노트 단계",
        );
        shot(&mut p, &format!("{width}-3-note"));

        // 「노트」 탭: 다른 화면에 갔다가 누르면 마지막에 보던 단계(그 노트)로 돌아오고, 노트 안에서 누르면 나무다
        p.goto("https://engram.test/tabs");
        p.wait_shown(tab);
        p.tap(tab);
        p.wait_for("location.pathname === '/item/7'");
        a.eq(p.eval("location.search"), json!("?in=area%3A20"), "보던 노트로 돌아온다");
        p.wait_shown(tab);
        p.tap(tab);
        p.wait_for("location.pathname === '/notes' && document.body.classList.contains('nt1')");
        a.eq(p.eval(SEEN)["at"].clone(), json!("/notes#ntree"), "노트 안에서 누르면 나무");
        // 「< 목록 이름」 으로 돌아간 그 목록: 노트 화면의 줄을 누르면 목록 단계다
        p.goto("https://engram.test/item/7?in=area%3A20");
        p.wait_shown(".nlist .nall");
        p.tap(".nlist .nall");
        p.wait_for("location.pathname === '/notes' && location.search === '?area=20'");
        p.wait_shown("main ul.log > li");
        a.eq(p.eval(SEEN)["up"].clone(), json!("집1"), "노트에서 목록으로");

        // [+]: 한 줄 남기기 칸이 찾기 칸 아래에 펴진다([+] 는 그 위 머리 줄에 그대로 있어 다시 누르면 닫힌다). 글 칸과 「편집기」 가 한 줄이고 「남기기」 까지 칸 안에 있다(글 칸에 커서가 있는 동안은 도구 줄이 둘째 줄에 선다)
        p.tap(".nplus");
        p.wait_shown("form.note[data-line] textarea");
        p.wait_animations();
        let sheet = p.eval(
            r#"(() => { const q = x => document.querySelector(x), f = q('form.note[data-line]').getBoundingClientRect(),
                row = ['textarea', '.nfull'].map(x => Math.round(q('form.note[data-line] > ' + x).getBoundingClientRect().top)), b = q('form.note[data-line] > button.pri').getBoundingClientRect();
              return { open: q('.nplus').getAttribute('aria-expanded'), inside: f.left >= 0 && f.right <= innerWidth && f.top >= q('.nplus').getBoundingClientRect().bottom - 1 && f.bottom <= innerHeight,
                oneRow: new Set(row).size, send: b.width > 0 && b.right <= f.right && b.bottom <= f.bottom, editor: q('form.note[data-line] .nfull').getAttribute('href'),
                focus: document.activeElement === q('form.note[data-line] textarea'), over: document.documentElement.scrollWidth - innerWidth }; })()"#,
        );
        a.eq(
            sheet,
            json!({"open": "true", "inside": true, "oneRow": 1, "send": true, "editor": "/notes/new?tag=%EB%A9%94%EB%AA%A8", "focus": true, "over": 0}),
            "[+] 로 연 칸",
        );
        a.eq(p.eval(PLUS)["top"].clone(), json!(true), "칸이 열려도 [+] 는 가려지지 않는다");
        shot(&mut p, &format!("{width}-4-plus"));
        // 쓰고 Enter 면 남긴다. 남긴 뒤 화면을 갈아 끼워도 칸은 열린 채다(이어서 쓴다)
        p.type_text("폰에서 남기는 글");
        p.press("Enter");
        p.until("남기기 요청", |_| posts.borrow().iter().any(|body| body.to_string().contains("폰에서 남기는 글")));
        p.wait_for("document.querySelector('form.note[data-line] textarea').value === ''");
        a.eq(p.eval(SEEN)["line"].clone(), json!(true), "남긴 뒤에도 칸이 열려 있다");
        // 칸 밖을 누르면 닫힌다. Esc 로도 닫힌다
        p.eval("document.activeElement.blur()");
        let (x, y) = (f64::from(width) / 2.0, f64::from(height) * 0.7);
        p.call("Input.dispatchTouchEvent", json!({"type": "touchStart", "touchPoints": [{"x": x, "y": y}]}));
        p.call("Input.dispatchTouchEvent", json!({"type": "touchEnd", "touchPoints": []}));
        p.wait_for("!document.body.classList.contains('npl')");
        a.eq(
            (p.eval(SEEN)["line"].clone(), p.attr(".nplus", "aria-expanded")),
            (json!(false), Some("false".to_owned())),
            "칸 밖을 누르면 닫힌다",
        );
        p.tap("main > .nup");
        p.wait_for("document.body.classList.contains('nt1')");
        p.tap(".nplus");
        p.wait_shown("form.note[data-line] textarea");
        // 나무 단계에서 남겨도(화면을 갈아 끼운다) 나무 단계 그대로다
        p.type_text("나무에서 남기는 글");
        p.press("Enter");
        p.until("나무에서 남기기 요청", |_| posts.borrow().iter().any(|body| body.to_string().contains("나무에서 남기는 글")));
        p.wait_for("document.querySelector('form.note[data-line] textarea').value === ''");
        p.press("Escape");
        p.wait_for("!document.body.classList.contains('npl')");
        let got = p.eval(SEEN);
        a.eq(
            (got["tree"].clone(), got["list"].clone(), got["line"].clone(), got["step"].clone(), got["over"].clone()),
            (json!(true), json!(false), json!(false), json!(true), json!(0)),
            format!("갈아 끼운 뒤에도 나무 단계 {got}"),
        );
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, format!("{width}: 폰 세 단계"));
    }

    // 넓은 화면은 그대로다: 주소에 #ntree 가 붙어도 나무 | 목록 두 칸이다. 폰용 줄(「< 목록 이름」)은 없다.
    // 한 줄 남기기 칸은 넓은 화면에서도 접혀 있고(2026-12-21) [+] 는 제목 줄 안 오른쪽에 선다(자리와 여닫기는 browser_notes_head)
    let mut p = b.page(View::new(1440, 900), |r: &Req| match r.pathname() {
        "/notes" => Answer::html(&web.body(r.path()), ""),
        _ => Answer::Abort,
    });
    p.goto("https://engram.test/notes?area=20#ntree");
    p.wait_shown("main .ndense");
    let mut a = Asserts::default();
    let got = p.eval(SEEN);
    a.eq(
        with(&got, json!({"first": null})),
        json!({"tree": true, "head": true, "find": true, "bar": true, "list": true, "up": null, "line": false, "plus": true, "first": null,
               "step": true, "at": "/notes?area=20#ntree", "over": 0}),
        "넓은 화면",
    );
    a.eq(p.rect("main > details.ntree").w, 220.0, "나무 칸 폭");
    a.eq(
        p.eval("document.querySelector('.nplus').parentElement === document.querySelector('main > .head')"),
        json!(true),
        "[+] 는 제목 줄 안",
    );
    shot(&mut p, "1440");
    a.check(&mut c, "1440: 넓은 화면은 그대로");
}

/// 폰에서 보던 자리(2026-12-20, 5차 평가 3.3절 5·6). 낮은 화면(390x560)이라 목록도 나무도 화면보다 길다.
/// 「더 보기」 로 100줄을 받고 61번째 노트를 열었다가 「< 목록 이름」 으로 돌아오면 100줄과 그 스크롤 그대로다(뒤로 가기와 같다).
/// 주소를 쳐서 연 노트처럼 온 목록이 없으면 예전대로 그 목록을 새로 연다. 목록에서 「<」 로 나무에 가면 탭으로 들어올 때처럼 맨 위다.
#[test]
fn phone_comes_back_to_the_place_it_left() {
    let rows = |n: i64| {
        let items: Vec<_> = (1..=n).map(|i| note_row(i, &format!("노트 {i}"), json!(["메모"]), "본문 첫 줄")).collect();
        with(&notes(), json!({"total": 120, "tags": [{"tag": "메모", "n": 120}], "items": items}))
    };
    let areas: Vec<_> = (20..34).map(|id| json!({"id": id, "name": format!("영역 {id}"), "parent_id": null, "n": 120})).collect();
    let tree = json!({
        "total": 993, "bot": 133, "pinned": 2, "loose": 812,
        "areas": areas, "projects": [], "types": [], "tags": [{"tag": "메모", "n": 120}], "today": []
    });
    let note = with(
        &said(),
        json!({"id": 61, "title": "노트 61", "body": "본문", "body_parts": 1, "body_part": 1, "project_id": null, "tags": ["메모"], "created_by": "user",
               "areas": [{"id": 20, "name": "집", "link_id": 1, "via": null, "parent": null}]}),
    );
    let web = Web::with(
        board()
            .set("/items?kind=note&by=user&area=20&limit=50", rows(50))
            .set("/items?kind=note&by=user&area=20&limit=100", rows(100))
            .set(format!("/note_tree?day={}", now_day()), tree)
            .set("/item?id=61", note)
            .set("/links?id=61", json!({"out": [], "in": []})),
        Opts { owner: Some("user"), ..Opts::default() },
    );
    let mut c = Checks::new("browser_notes_steps.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 560).phone(), |r: &Req| match r.pathname() {
        "/notes" | "/item/61" if r.method == "GET" => Answer::html(&web.body(r.path()), ""),
        _ => Answer::Abort,
    });
    let mut a = Asserts::default();
    const AT: &str =
        "({ at: location.pathname + location.search, rows: document.querySelectorAll('main ul.log > li').length, y: Math.round(scrollY) })";
    let row = "main ul.log a[href^='/item/61?']";

    p.goto("https://engram.test/notes?area=20");
    p.wait_shown("main p.more a");
    p.eval("document.querySelector('main p.more a').scrollIntoView({block: 'center'})");
    p.tap("main p.more a");
    p.wait_for("document.querySelectorAll('main ul.log > li').length === 100");
    p.eval(&format!("document.querySelector(\"{row}\").scrollIntoView({{block: 'center'}})"));
    let left = p.eval(AT);
    a.ok(left["y"].as_i64().is_some_and(|y| y > 2000), format!("61번째 줄까지 내려왔다 {left}"));
    a.eq(left["at"].clone(), json!("/notes?area=20&n=100"), "더 보기는 주소에 줄 수를 싣는다");
    p.tap(row);
    p.wait_for("location.pathname === '/item/61'");
    p.wait_shown(".nlist .nall");
    a.eq(p.attr(".nlist .nall", "href"), Some("/notes?area=20".to_owned()), "노트의 「< 목록 이름」 은 그 목록의 주소");
    // 온 목록으로 되돌아간다: 100줄, 보던 스크롤
    p.tap(".nlist .nall");
    p.wait_for("location.pathname === '/notes'");
    p.wait_for("document.querySelectorAll('main ul.log > li').length === 100");
    p.wait_for(&format!("Math.abs(scrollY - {}) < 4", left["y"]));
    let back = p.eval(AT);
    a.eq(back, left.clone(), "「< 목록 이름」 으로 돌아오면 받은 줄과 스크롤이 그대로");
    a.eq(p.eval("history.length"), json!(3), "새 쪽을 쌓지 않고 뒤로 간 것이다(빈 탭, 목록, 노트)");

    // 온 목록이 없는 노트(주소로 바로 엶): 예전대로 그 목록을 새로 연다
    p.goto("https://engram.test/item/61?in=area%3A20");
    p.wait_shown(".nlist .nall");
    p.tap(".nlist .nall");
    p.wait_for("location.pathname === '/notes' && location.search === '?area=20'");
    p.wait_shown("main ul.log > li");
    a.eq(p.eval(AT), json!({"at": "/notes?area=20", "rows": 50, "y": 0}), "온 목록이 없으면 그 목록을 새로 연다");

    // 목록 -> 나무: 「<」 를 누르면 나무 머리로 뛰지 않고 맨 위다(탭으로 들어올 때와 같은 모양)
    p.tap("main > .nup");
    p.wait_for("document.body.classList.contains('nt1')");
    p.wait_animations();
    let tree = p.eval(
        "({ y: Math.round(scrollY), head: Math.round(document.querySelector('main > .head').getBoundingClientRect().top) >= 0, \
            long: document.documentElement.scrollHeight - innerHeight > 200, over: document.documentElement.scrollWidth - innerWidth })",
    );
    a.eq(tree, json!({"y": 0, "head": true, "long": true, "over": 0}), "나무 단계는 맨 위에서 시작한다(나무가 화면보다 길어도)");
    a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
    drop(p);
    a.check(&mut c, "390: 폰에서 보던 자리");
}
