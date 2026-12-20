//! 나무의 태그 가지(2026-12-21, 노트 3-2). 1440px 와 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 도구 줄: 좁히기 칸, 「이름순」 단추, 태그 정리(`/tags`) 링크. 이름순은 기기에 남고, 좁히면 숨겨 둔 한 번 쓴 태그도 걸린다.
//! 칸을 비우고 많이 쓴 순으로 돌아가면 서버가 그린 자리(많이 쓴 20개, 「그 밖」, 숨긴 줄)로 되돌아간다.
//! 좁히기 칸에 친 글자는 쓰던 글로 치지 않고, 1분 새로 고침이 나무를 갈아 끼워도 좁힌 채로 남는다.
//! 태그 줄을 ⌘-클릭하면 지금 목록의 조건에 그 태그를 더하고(든 태그면 뺀다), 그냥 누르면 예전처럼 그 태그 하나로 바꾼다. 노트 화면의 나무에서도 같다.
//! 중첩 태그(노트 3-1): `요리/메인` 은 `요리` 줄 밑에 접혀 선다. 접고 편 것은 기기에 남고, 이름순과 좁히기가 가지 안의 줄에도 먹는다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, json};

/// `TAG_BRANCH_SHOTS=<폴더>` 를 주면 화면을 PNG 로 남긴다(눈으로 볼 때만).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("TAG_BRANCH_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const OVER: &str = "document.documentElement.scrollWidth - innerWidth";
/// 태그 가지에서 보이는 태그 줄의 이름(위에서부터).
const SHOWN: &str =
    "[...document.querySelectorAll('.ntr li.tgr')].filter(x => x.checkVisibility()).map(x => x.querySelector('.tn').textContent)";
/// 도구 줄의 세 칸이 나무 칸 안에 한 줄로 서 있는가, 그리고 화면이 가로로 넘치지 않는가.
const BAR: &str = r#"(() => { const bar = document.querySelector('.ntr li.tgb'), box = bar.getBoundingClientRect(), xs = [...bar.children].map(x => x.getBoundingClientRect());
  return { kids: [...bar.children].map(x => x.tagName), row: xs.every(r => r.width > 0 && r.left >= box.left && r.right <= box.right + 1 && r.top < box.bottom && r.bottom > box.top),
    apart: xs.every((r, i) => !i || r.left >= xs[i - 1].right), wide: xs[0].width >= 60, inside: box.left >= 0 && box.right <= innerWidth,
    over: document.documentElement.scrollWidth - innerWidth }; })()"#;
/// 표시된 태그 줄과 그 표시.
const MARKS: &str = "[...document.querySelectorAll('.ntr li.tgr a[aria-current]')].map(a => a.querySelector('.tn').textContent + ':' + a.getAttribute('aria-current')).sort()";

fn enc(pairs: &[(&str, &str)]) -> String {
    engram_core::py::urlencode(pairs)
}

/// 접는 표시(줄 맨 앞)를 눌러 가지를 편다.
fn unfold(p: &mut Page<'_>, key: &str, phone: bool) {
    let sel = format!(".ntr details[data-k='{key}'] > summary");
    p.eval(&format!("document.querySelector(\"{sel}\").scrollIntoView({{block: 'center'}})"));
    let r = p.rect(&sel);
    let (x, y) = (r.x + if phone { r.h / 2.0 } else { 9.0 }, r.y + r.h / 2.0);
    if phone {
        p.call("Input.dispatchTouchEvent", json!({"type": "touchStart", "touchPoints": [{"x": x, "y": y}]}));
        p.call("Input.dispatchTouchEvent", json!({"type": "touchEnd", "touchPoints": []}));
    } else {
        p.click_at(x, y);
    }
    p.wait_for(&format!("document.querySelector(\".ntr details[data-k='{key}']\").open"));
    p.wait_animations();
}

/// 이름이 `name` 인 태그 줄의 링크를 누른다. `meta` 면 ⌘ 를 누른 채다.
fn click_tag(p: &mut Page<'_>, name: &str, meta: bool) {
    p.eval(&format!(
        "[...document.querySelectorAll('.ntr li.tgr a.tl')].find(a => a.querySelector('.tn').textContent === '{name}').setAttribute('data-hit', '')"
    ));
    p.eval("document.querySelector('.ntr a[data-hit]').scrollIntoView({block: 'center'})");
    let r = p.rect(".ntr a[data-hit]");
    let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    if meta {
        for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
            let button = if kind == "mouseMoved" { "none" } else { "left" };
            p.call(
                "Input.dispatchMouseEvent",
                json!({"type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": 1, "modifiers": 4}),
            );
        }
    } else {
        p.click_at(x, y);
    }
}

/// 화면이 뜨고 도구 줄이 선 뒤, 폰이면 나무 단계로 간다. 태그 가지가 접혀 있으면 편다.
fn ready(p: &mut Page<'_>, phone: bool) {
    p.wait_shown("main .ndense");
    p.wait_for("!!document.querySelector('.ntr li.tgb > button')");
    if phone {
        p.tap("main > .nup");
        p.wait_for("document.body.classList.contains('nt1') && document.querySelector('main > details.ntree').open");
        p.wait_animations();
    }
    if !p.eval("document.querySelector(\".ntr details[data-k='tags']\").open").as_bool().unwrap() {
        unfold(p, "tags", phone);
    }
}

#[test]
fn tag_branch_sorts_narrows_and_adds_to_the_condition() {
    // 많이 쓴 20개(이름은 쓴 횟수와 다른 순서), 「그 밖」 셋, 한 번 쓴 태그 셋
    let top: Vec<String> = (0..20).map(|i| format!("태그{:02}", (i * 7) % 20)).collect();
    let mut tags: Vec<_> = top.iter().enumerate().map(|(i, t)| json!({"tag": t, "n": 60 - i})).collect();
    tags.extend(
        [("제주여행", 5), ("가을", 3), ("카페", 2), ("제주", 1), ("봄", 1), ("이름이 아주 길어서 나무 칸을 넘칠 만한 태그", 1)]
            .map(|(t, n)| json!({"tag": t, "n": n})),
    );
    let tree =
        json!({"total": 993, "bot": 133, "pinned": 2, "loose": 812, "areas": [], "projects": [], "types": [], "tags": tags, "today": []});
    let list = |title: &str, tags: &[&str]| {
        let chips: Vec<_> = tags.iter().map(|t| json!({"tag": t, "n": 5})).collect();
        with(&notes(), json!({"total": 1, "tags": chips, "items": [note_row(7, title, json!(tags), "본문 첫 줄")]}))
    };
    let items = |tags: &[&str]| {
        let mut q = vec![("kind", "note")];
        q.extend(tags.iter().map(|t| ("tag", *t)));
        q.extend([("by", "user"), ("limit", "50")]);
        format!("/items?{}", enc(&q))
    };
    let note = with(
        &said(),
        json!({"id": 7, "title": "태그 노트", "body": "본문", "body_parts": 1, "body_part": 1, "project_id": null, "tags": ["태그00"], "created_by": "user"}),
    );
    let day = now_day();
    let web = Web::with(
        board()
            .set(items(&[]), list("내가 쓴 노트", &[]))
            .set(items(&["제주여행"]), list("제주여행 노트", &["제주여행"]))
            .set(items(&["제주여행", "태그07"]), list("둘 다 단 노트", &["제주여행", "태그07"]))
            .set(items(&["태그07"]), list("태그07 노트", &["태그07"]))
            .set(items(&["태그00"]), list("태그00 노트", &["태그00"]))
            .set(items(&["태그00", "태그07"]), list("노트 화면에서 더한 목록", &["태그00", "태그07"]))
            .set("/item?id=7", note)
            .set("/links?id=7", json!({"out": [], "in": []}))
            .set(format!("/note_tree?day={day}"), tree),
        Opts { owner: Some("user"), ..Opts::default() },
    );
    let by_name: Vec<String> = {
        let mut v = top.clone();
        v.sort();
        ["가을", "제주여행", "카페"].iter().map(|s| (*s).to_owned()).chain(v).collect()
    };
    let mut c = Checks::new("browser_tag_branch.rs");
    let mut b = common::browser();
    for (width, phone) in [(1440, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" | "/item/7" => Answer::html(&web.body(r.path()), ""),
            _ => Answer::Abort,
        });
        let first = "main ul.log > li a[href^='/item/']";
        let (find, sort) = (".ntr li.tgb > input", ".ntr li.tgb > button");
        let ready = |p: &mut Page<'_>| ready(p, phone);
        let tap = |p: &mut Page<'_>, sel: &str| {
            p.eval(&format!("document.querySelector(\"{sel}\").scrollIntoView({{block: 'center'}})"));
            if phone { p.tap(sel) } else { p.click(sel) }
        };
        p.goto("https://engram.test/notes");
        ready(&mut p);
        let mut a = Asserts::default();

        // 처음: 많이 쓴 순 20줄. 「그 밖」 은 접혀 있고 한 번 쓴 태그는 숨어 있다. 도구 줄은 칸, 단추, 링크 순서로 한 줄이다
        a.eq(p.eval(SHOWN), json!(top), "많이 쓴 순 20줄");
        a.eq(
            p.eval(BAR),
            json!({"kids": ["INPUT", "BUTTON", "A"], "row": true, "apart": true, "wide": true, "inside": true, "over": 0}),
            "도구 줄이 나무 칸 안에 한 줄로",
        );
        a.eq(
            (p.attr(".ntr li.tgb > a", "href"), p.text(".ntr li.tgb > a"), p.attr(sort, "aria-pressed")),
            (Some("/tags".to_owned()), "정리".to_owned(), Some("false".to_owned())),
            "태그 정리 링크와 꺼진 이름순 단추",
        );
        a.eq(p.count(".ntr details[data-k='tags-more'] > ul > li.tgr"), 3, "「그 밖」 에 세 줄");
        shot(&mut p, &format!("{width}-1-first"));

        // 이름순: 두 번 넘게 쓴 태그가 모두 한 줄로 이름순이고 「그 밖」 은 없다. 기기에 남아 다시 열어도 이름순이다
        tap(&mut p, sort);
        p.wait_for("document.querySelector('.ntr li.tgb > button').getAttribute('aria-pressed') === 'true'");
        a.eq(p.eval(SHOWN), json!(by_name), "이름순");
        a.ok(!p.visible(".ntr details[data-k='tags-more']"), "이름순에는 「그 밖」 가지가 없다");
        a.eq(p.eval("localStorage.getItem('ntsort')"), json!("name"), "이름순이 기기에 남는다");
        a.eq(p.eval(OVER), json!(0), "이름순 넘침 없음");
        shot(&mut p, &format!("{width}-2-by-name"));
        p.goto("https://engram.test/notes");
        ready(&mut p);
        a.eq(p.eval(SHOWN), json!(by_name), "다시 열어도 이름순");

        // 좁히기: 한 번 쓴 태그도 걸린다. 대소문자와 앞뒤 빈칸은 가리지 않는다. Esc 로 비우면 돌아온다
        p.fill(find, " 제주");
        a.eq(p.eval(SHOWN), json!(["제주", "제주여행"]), "좁히면 한 번 쓴 태그도(이름순)");
        a.ok(!p.visible(".ntr a.tl[href='/tags?max=1']"), "좁히는 동안에는 「한 번 쓴 태그」 줄이 숨는다");
        a.eq(p.eval(OVER), json!(0), "좁힌 화면 넘침 없음");
        shot(&mut p, &format!("{width}-3-narrowed"));
        p.fill(find, "이름이");
        a.eq(p.eval(BAR)["over"].clone(), json!(0), "긴 이름의 태그가 걸려도 넘치지 않는다");
        a.eq(
            p.eval("(() => { const r = document.querySelector('.ntr li.tgr:not([hidden]) a.tl').getBoundingClientRect(); return r.right <= innerWidth && r.width > 0; })()"),
            json!(true),
            "긴 이름은 줄 안에서 잘린다",
        );
        p.fill(find, "없는태그");
        a.eq(p.eval(SHOWN), json!([]), "맞는 태그가 없으면 줄이 없다");
        p.press("Escape");
        a.eq((p.value(find), p.eval(SHOWN)), (String::new(), json!(by_name)), "Esc 로 비우면 돌아온다");
        a.ok(p.visible(".ntr a.tl[href='/tags?max=1']"), "「한 번 쓴 태그」 줄이 다시 보인다");

        // 이름순을 끄면 서버가 그린 자리로: 많이 쓴 20줄, 「그 밖」 셋(순서 그대로), 숨은 줄 셋. 기억도 지워진다
        tap(&mut p, sort);
        p.wait_for("document.querySelector('.ntr li.tgb > button').getAttribute('aria-pressed') === 'false'");
        a.eq(p.eval(SHOWN), json!(top), "많이 쓴 순으로 돌아옴");
        a.eq(
            p.eval("[...document.querySelectorAll(\".ntr details[data-k='tags-more'] > ul > li.tgr .tn\")].map(x => x.textContent)"),
            json!(["제주여행", "가을", "카페"]),
            "「그 밖」 의 줄이 제자리에",
        );
        a.ok(p.visible(".ntr details[data-k='tags-more'] > summary"), "「그 밖」 가지가 다시 보인다");
        a.eq(p.eval("localStorage.getItem('ntsort')"), json!(null), "기억이 지워진다");

        // 많이 쓴 순에서 좁히면 많이 쓴 것부터다. Enter 는 걸린 첫 태그의 목록을 연다
        p.fill(find, "제주");
        a.eq(p.eval(SHOWN), json!(["제주여행", "제주"]), "좁히면 많이 쓴 것부터");
        // 친 글자는 쓰던 글이 아니다(1분 새로 고침, j·k 가 멈추지 않는다). 새로 고침이 나무를 갈아 끼워도 좁힌 채다
        a.eq(p.eval("!!dirty()"), json!(false), "좁히기 칸의 글자는 쓰던 글이 아니다");
        p.eval("document.querySelector('.ntr li.tgb').dataset.old = '1'; reload().then(() => 0)");
        p.wait_for("!document.querySelector('.ntr li.tgb').dataset.old && !!document.querySelector('.ntr li.tgb > button')");
        a.eq((p.value(find), p.eval(SHOWN)), ("제주".to_owned(), json!(["제주여행", "제주"])), "갈아 끼운 뒤에도 좁힌 채");
        p.focus(find);
        p.press("Enter");
        p.wait_for("new URLSearchParams(location.search).get('tag') === '제주여행'");
        ready(&mut p);
        a.eq(p.text(first), "제주여행 노트".to_owned(), "Enter 로 연 태그 목록");
        a.eq(p.eval(MARKS), json!(["제주여행:page"]), "그 태그 줄이 표시된다");
        a.eq(p.value(find), String::new(), "새 화면의 칸은 비어 있다");

        if !phone {
            // ⌘-클릭: 지금 조건에 더한다. 둘 다 표시되고 목록은 두 태그를 다 단 노트다. 쪽은 이 탭에서 바뀐다(새 탭이 아니다)
            click_tag(&mut p, "태그07", true);
            p.wait_for("new URLSearchParams(location.search).getAll('tag').join() === '제주여행,태그07'");
            ready(&mut p);
            a.eq(p.text(first), "둘 다 단 노트".to_owned(), "⌘-클릭으로 더한 목록");
            a.eq(p.eval(MARKS), json!(["제주여행:true", "태그07:true"]), "조건에 든 태그가 다 표시된다");
            a.eq(p.eval(OVER), json!(0), "두 태그 목록 넘침 없음");
            shot(&mut p, &format!("{width}-4-two-tags"));
            // 든 태그를 ⌘-클릭하면 뺀다
            click_tag(&mut p, "제주여행", true);
            p.wait_for("new URLSearchParams(location.search).getAll('tag').join() === '태그07'");
            ready(&mut p);
            a.eq((p.text(first), p.eval(MARKS)), ("태그07 노트".to_owned(), json!(["태그07:page"])), "든 태그를 ⌘-클릭하면 빠진다");
            // 그냥 누르면 예전처럼 그 태그 하나로 바뀐다
            click_tag(&mut p, "태그00", false);
            p.wait_for("new URLSearchParams(location.search).getAll('tag').join() === '태그00'");
            ready(&mut p);
            a.eq(p.text(first), "태그00 노트".to_owned(), "그냥 누르면 그 태그 하나");

            // 노트 화면의 나무: 목록 칸이 보여 주는 목록(태그00)의 조건에 더해 그 목록을 /notes 로 연다
            p.goto(&format!("https://engram.test/item/7?{}", enc(&[("in", "tag:태그00")])));
            p.wait_for("!!document.querySelector('.ntr li.tgb > button') && !!document.querySelector('main > aside.nlist a.nall')");
            a.eq(p.eval(BAR)["over"].clone(), json!(0), "노트 화면 넘침 없음");
            click_tag(&mut p, "태그07", true);
            p.wait_for("location.pathname === '/notes' && new URLSearchParams(location.search).getAll('tag').join() === '태그00,태그07'");
            ready(&mut p);
            a.eq(p.text(first), "노트 화면에서 더한 목록".to_owned(), "노트 화면의 나무에서 ⌘-클릭");
        }

        // 「이 가지만」 으로 태그를 뿌리로 세워도 도구 줄이 서고 좁혀진다
        p.goto("https://engram.test/notes?root=tags");
        p.wait_shown("main .ndense");
        p.wait_for("!!document.querySelector('.ntr li.tgb > button')");
        if phone {
            p.tap("main > .nup");
            p.wait_for("document.body.classList.contains('nt1')");
            p.wait_animations();
        }
        a.eq(p.eval(SHOWN).as_array().map(Vec::len), Some(23), "뿌리 나무는 두 번 넘게 쓴 태그를 다 편다");
        p.fill(find, "봄");
        a.eq(p.eval(SHOWN), json!(["봄"]), "뿌리 나무에서도 좁혀진다");
        a.eq(
            p.eval(BAR),
            json!({"kids": ["INPUT", "BUTTON", "A"], "row": true, "apart": true, "wide": true, "inside": true, "over": 0}),
            "뿌리 나무의 도구 줄",
        );
        shot(&mut p, &format!("{width}-5-root"));
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{width}: 태그 가지"));
    }
}

/// 보이는 태그 줄(윗가지와 아랫가지)의 이름. 아랫가지는 끝 글자만 적힌다.
const ROWS: &str = "[...document.querySelectorAll('.ntr li:is(.tgr, .tgc)')].filter(x => x.checkVisibility()).map(x => x.querySelector('.tn').textContent)";

/// 중첩 태그(노트 3-1): 아랫가지는 윗가지 밑에 접혀 있고, 펴면 들여 선다. 편 것은 기기에 남는다.
/// 이름순은 가지 안도 세우고, 좁히면 걸린 줄과 그 윗가지만 펴져 남는다. 비우면 접힌 것이 돌아온다. ⌘-클릭은 아랫가지도 조건에 더한다.
#[test]
fn nested_tags_fold_sort_and_narrow() {
    let long = "한번/아래쪽 이름이 아주 길어서 나무 칸을 넘칠 만한 태그";
    // core.note_tree 가 주는 모양: 윗가지 줄이 같이 오고(차 는 그 이름을 단 노트가 없다) 많이 쓴 순이다. 뿌리 20줄 뒤는 「그 밖」(메모, 차), 한 번 쓴 뿌리(봄, 한번)는 숨는다
    let mut tags = vec![json!({"tag": "요리", "n": 70})];
    tags.extend((0..19).map(|i| json!({"tag": format!("태그{i:02}"), "n": 60 - i})));
    tags.extend(
        [
            ("메모", 5),
            ("요리/메인", 4),
            ("차", 3),
            ("요리/메인/면", 2),
            ("요리/후식", 2),
            ("차/브랜드", 2),
            ("봄", 1),
            ("요리/국", 1),
            ("차/잎", 1),
            ("한번", 1),
            (long, 1),
        ]
        .map(|(t, n)| json!({"tag": t, "n": n})),
    );
    let tree =
        json!({"total": 993, "bot": 133, "pinned": 2, "loose": 812, "areas": [], "projects": [], "types": [], "tags": tags, "today": []});
    let list = |title: &str, tags: &[&str]| {
        let chips: Vec<_> = tags.iter().map(|t| json!({"tag": t, "n": 2})).collect();
        with(&notes(), json!({"total": 1, "tags": chips, "items": [note_row(7, title, json!(tags), "본문 첫 줄")]}))
    };
    let items = |tags: &[&str]| {
        let mut q = vec![("kind", "note")];
        q.extend(tags.iter().map(|t| ("tag", *t)));
        q.extend([("by", "user"), ("limit", "50")]);
        format!("/items?{}", enc(&q))
    };
    let web = Web::with(
        board()
            .set(items(&[]), list("내가 쓴 노트", &[]))
            .set(items(&["요리/메인/면"]), list("면 노트", &["요리/메인/면"]))
            .set(items(&["요리/메인/면", "요리/후식"]), list("면과 후식 노트", &["요리/메인/면", "요리/후식"]))
            .set(format!("/note_tree?day={}", now_day()), tree),
        Opts { owner: Some("user"), ..Opts::default() },
    );
    let open =
        |p: &mut Page<'_>, key: &str| p.eval(&format!("document.querySelector(\".ntr details[data-k='{key}']\").open")).as_bool().unwrap();
    let mut c = Checks::new("browser_tag_branch.rs");
    let mut b = common::browser();
    for (width, phone) in [(1440, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" => Answer::html(&web.body(r.path()), ""),
            _ => Answer::Abort,
        });
        let (find, sort) = (".ntr li.tgb > input", ".ntr li.tgb > button");
        let tap = |p: &mut Page<'_>, sel: &str| {
            p.eval(&format!("document.querySelector(\"{sel}\").scrollIntoView({{block: 'center'}})"));
            if phone { p.tap(sel) } else { p.click(sel) }
        };
        let kids = |p: &mut Page<'_>, key: &str| {
            p.eval(&format!(
                "[...document.querySelectorAll(\".ntr details[data-k='{key}'] > ul > li\")].map(x => x.querySelector('.tn').textContent)"
            ))
        };
        p.goto("https://engram.test/notes");
        ready(&mut p, phone);
        let mut a = Asserts::default();

        // 처음: 아랫가지는 접혀 있다. 윗가지 줄의 수는 아랫가지까지 센 수다
        let rows = p.eval(ROWS);
        a.eq((rows[0].clone(), rows.as_array().map(Vec::len)), (json!("요리"), Some(20)), "뿌리 20줄만 보인다");
        a.eq(p.text(".ntr details[data-k='t:요리'] > summary .c"), "70".to_owned(), "윗가지의 수");
        a.ok(!open(&mut p, "t:요리"), "아랫가지는 접혀 있다");

        // 펴면 아랫가지가 많이 쓴 순으로 들여 선다. 이름은 끝 글자만이다. 한 단 더 펴진다
        unfold(&mut p, "t:요리", phone);
        a.eq(kids(&mut p, "t:요리"), json!(["메인", "후식", "국"]), "아랫가지는 많이 쓴 순");
        unfold(&mut p, "t:요리/메인", phone);
        a.eq(
            p.eval(ROWS).as_array().map(|r| r[..5].to_vec()),
            Some(vec![json!("요리"), json!("메인"), json!("면"), json!("후식"), json!("국")]),
            "두 단을 편 줄",
        );
        a.eq(
            p.eval("(() => { const x = k => document.querySelector(`.ntr details[data-k='${k}'] > summary .tn`).getBoundingClientRect().left, leaf = [...document.querySelectorAll('.ntr li.tgc > a .tn')].find(t => t.textContent === '면').getBoundingClientRect(); return x('t:요리') < x('t:요리/메인') && x('t:요리/메인') < leaf.left && leaf.right <= innerWidth; })()"),
            json!(true),
            "아랫가지는 단마다 들여 선다",
        );
        a.eq(p.eval(OVER), json!(0), "편 가지 넘침 없음");
        shot(&mut p, &format!("{width}-6-nested"));

        // 편 것은 기기에 남는다
        p.goto("https://engram.test/notes");
        ready(&mut p, phone);
        a.ok(open(&mut p, "t:요리") && open(&mut p, "t:요리/메인") && !open(&mut p, "t:차"), "다시 열어도 편 가지는 펴져 있다");

        // 이름순: 뿌리도 가지 안도 이름순이다. 끄면 많이 쓴 순으로 돌아온다
        tap(&mut p, sort);
        p.wait_for("document.querySelector('.ntr li.tgb > button').getAttribute('aria-pressed') === 'true'");
        a.eq(kids(&mut p, "t:요리"), json!(["국", "메인", "후식"]), "이름순은 가지 안도 세운다");
        a.eq(p.eval(ROWS).as_array().map(|r| r[..2].to_vec()), Some(vec![json!("메모"), json!("요리")]), "이름순의 뿌리");
        tap(&mut p, sort);
        p.wait_for("document.querySelector('.ntr li.tgb > button').getAttribute('aria-pressed') === 'false'");
        a.eq(kids(&mut p, "t:요리"), json!(["메인", "후식", "국"]), "끄면 가지 안도 많이 쓴 순");

        // 좁히기: 걸린 줄과 그 윗가지만 남고 가지가 펴진다. 태그 전체 이름(요리/후)으로도 걸린다. 접혀 있던 가지와 숨은 뿌리 밑의 줄도 걸린다
        p.fill(find, "면");
        a.eq(p.eval(ROWS), json!(["요리", "메인", "면"]), "아랫가지 이름으로 좁히기");
        p.fill(find, "요리/후");
        a.eq(p.eval(ROWS), json!(["요리", "후식"]), "태그 전체 이름으로 좁히기");
        p.fill(find, "잎");
        a.eq((p.eval(ROWS), open(&mut p, "t:차")), (json!(["차", "잎"]), true), "접혀 있던 가지가 펴져 걸린다");
        p.fill(find, "아래쪽");
        a.eq(p.eval(ROWS), json!(["한번", "아래쪽 이름이 아주 길어서 나무 칸을 넘칠 만한 태그"]), "숨은 뿌리 밑의 줄도 걸린다");
        a.eq(p.eval(BAR)["over"].clone(), json!(0), "긴 아랫가지 이름이 걸려도 넘치지 않는다");
        shot(&mut p, &format!("{width}-7-nested-narrowed"));
        p.fill(find, "요리");
        a.eq(p.eval(ROWS), json!(["요리", "메인", "면", "후식", "국"]), "윗가지 이름이면 밑의 줄이 다 걸린다");
        // 비우면 접고 편 것이 치기 전으로 돌아온다
        p.press("Escape");
        a.ok(open(&mut p, "t:요리") && !open(&mut p, "t:차") && !open(&mut p, "t:한번"), "비우면 접힌 가지는 다시 접힌다");
        a.eq(p.eval(ROWS).as_array().map(Vec::len), Some(24), "비우면 처음 줄(뿌리 20 + 편 가지의 넷)");

        // Enter 는 걸린 첫 줄을 연다(그 윗가지가 아니다). 그 목록에서는 윗가지가 모두 펴지고 그 줄이 표시된다
        p.fill(find, "면");
        p.focus(find);
        p.press("Enter");
        p.wait_for("new URLSearchParams(location.search).get('tag') === '요리/메인/면'");
        ready(&mut p, phone);
        a.eq(p.text("main ul.log > li a[href^='/item/']"), "면 노트".to_owned(), "Enter 로 연 아랫가지 목록");
        a.eq(
            p.eval("[...document.querySelectorAll('.ntr a.tl[aria-current]')].map(x => x.querySelector('.tn').textContent + ':' + x.getAttribute('aria-current'))"),
            json!(["면:page"]),
            "아랫가지 줄이 표시된다",
        );
        a.eq(p.eval(OVER), json!(0), "아랫가지 목록 넘침 없음");

        if !phone {
            // ⌘-클릭: 아랫가지도 지금 조건에 더한다
            click_tag(&mut p, "후식", true);
            p.wait_for("new URLSearchParams(location.search).getAll('tag').join() === '요리/메인/면,요리/후식'");
            ready(&mut p, phone);
            a.eq(p.text("main ul.log > li a[href^='/item/']"), "면과 후식 노트".to_owned(), "⌘-클릭으로 더한 아랫가지");
            a.eq(p.eval(OVER), json!(0), "두 아랫가지 목록 넘침 없음");
        }
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{width}: 중첩 태그"));
    }
}
