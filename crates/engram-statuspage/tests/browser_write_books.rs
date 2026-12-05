//! 원고 고르기(/write)의 진행표를 Chrome 으로 연다. 원고마다 회차 수, 합계 글자, 목표를 채운 회차, 진행 분포 막대, 고친 날과
//! 「이어 쓰기 › 마지막에 고친 글」이 보인다. 줄은 `/ms/books` 가 준 차례(최근에 고친 순)이고, 회차가 없는 원고는 「글 N」에 목표 칸이 빈다.
//! `/ms/books` 가 없는 옛 API(404)에서는 이름만 보인다. 좁은 화면(390)은 원고마다 여러 줄이고 가로로 넘치지 않는다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

const URL: &str = "http://engram.test/write";

/// `/ms/books` 의 줄. `notes` 는 원고의 메모 칸(글자나 null)이고 글 수가 아니다.
fn book(id: i64, name: &str, over: Value) -> Value {
    common::with(
        &json!({"id": id, "name": name, "notes": null, "episodes": 0, "episodes_full": 0, "total_chars_sp": 0,
                "by_status": {}, "edited_at": null, "edited": null}),
        over,
    )
}

/// 원고 셋(7, 8, 9)과 보관한 원고 하나(10), 보통 프로젝트 하나. 요약은 8 이 먼저(최근에 고침)이고 9 는 요약에 없다. 30 은 목록에 없는 원고라 안 보인다.
fn routes() -> Routes {
    let year = now_day()[..4].to_owned();
    let rows = json!([
        listed_row(1, "engram", json!({})),
        listed_row(7, "유리 정원", json!({"type": "원고"})),
        listed_row(8, "등대지기 <1부>", json!({"type": "원고"})),
        listed_row(9, "빈 원고", json!({"type": "원고"})),
        listed_row(10, "접은 원고", json!({"type": "원고", "status": "보관", "stage": "보관"}))
    ]);
    let books = json!({"items": [
        book(8, "등대지기 <1부>", json!({"notes": "삼인칭 과거형.", "episodes": 91, "episodes_full": 58, "total_chars_sp": 412380,
            "by_status": {"": 10, "완성": 40, "구상": 10, "초고": 30, "수정": 10},
            "edited_at": format!("{year}-11-25T03:10:00+00:00"), "edited": {"id": 845, "title": "45화 빈 배 & 밧줄"}})),
        book(7, "유리 정원", json!({"notes": "일인칭 현재형.", "total_chars_sp": 68120, "by_status": {"": 38},
            "edited_at": "2024-10-02T01:00:00+00:00", "edited": {"id": 707, "title": "7장 온실"}})),
        book(30, "목록에 없는 원고", json!({"by_status": {"초고": 1}}))
    ]});
    board().set("/projects?all=1", rows).set("/ms/books", books)
}

fn open<'b>(b: &'b mut engram_testkit::browser::Browser, view: View, html: String) -> Page<'b> {
    let mut p = b.page(view, move |r: &Req| match r.navigation {
        true => Answer::html(&html, ""),
        false => Answer::Abort,
    });
    p.goto(URL);
    p.wait_shown("main .pnew");
    p
}

/// 가로 넘침이 없다.
fn fits(p: &mut Page<'_>) -> bool {
    p.eval("document.documentElement.scrollWidth <= innerWidth + 1").as_bool().unwrap_or(false)
}

/// 줄에서 보이는 칸의 글자들(머리 줄과 빈 칸은 뺀다).
fn cells(p: &mut Page<'_>, n: usize) -> Value {
    p.eval(&format!(
        "[...document.querySelectorAll('ul.wbooks > li:not(.h)')[{n}].querySelectorAll('.n > a, .num')].filter(e => e.offsetParent).map(e => e.innerText.trim()).filter(t => t)"
    ))
}

/// 진행 분포 막대의 칸 `(색 자리, 시작, 길이)`.
fn bars(p: &mut Page<'_>, n: usize) -> Value {
    p.eval(&format!(
        "[...document.querySelectorAll('ul.wbooks > li:not(.h)')[{n}].querySelectorAll('.wstack rect:not(.t)')].map(r => [r.getAttribute('class'), r.getAttribute('x'), r.getAttribute('width')])"
    ))
}

#[test]
fn wide_shows_progress_table() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_write_books.rs");
    let mut b = common::browser();
    let mut p = open(&mut b, View::new(1280, 800), w.body("/write"));
    let mut a = Asserts::default();
    a.eq(p.text("main .head .c"), "3".to_owned(), "원고 수는 틀 '원고'의 프로젝트 수다");
    a.eq(p.count("ul.wbooks > li:not(.h)"), 3, "원고 셋(보통 프로젝트와 목록에 없는 원고는 빠진다)");
    a.ok(p.visible("ul.wbooks > li.h"), "넓은 화면에는 머리 줄이 있다");
    a.eq(
        cells(&mut p, 0),
        json!(["등대지기 <1부>", "이어 쓰기 > 45화 빈 배 & 밧줄", "91화", "412,380자", "58 / 91", "11/25"]),
        "최근에 고친 원고가 먼저이고 회차 수, 합계 글자, 목표 달성 회차, 고친 날이 보인다",
    );
    a.eq(
        cells(&mut p, 1),
        json!(["유리 정원", "이어 쓰기 > 7장 온실", "글 38", "68,120자", "2024/10/2"]),
        "회차가 없는 원고는 글 수를 보이고 목표 칸은 비며, 다른 해의 날짜에는 해가 붙는다",
    );
    a.eq(cells(&mut p, 2), json!(["빈 원고"]), "요약에 없는 원고는 이름만 뒤에 둔다");
    a.eq(p.attr("ul.wbooks > li:not(.h) a.go", "href"), Some("/write/8?at=845".to_owned()), "'이어 쓰기'는 마지막에 고친 글로 간다");
    a.eq(p.attr("ul.wbooks > li:not(.h) .n > a", "href"), Some("/write/8".to_owned()), "이름은 원고 화면으로 간다");
    a.eq(
        bars(&mut p, 0),
        json!([["s1", "0.00", "10.00"], ["s2", "10.00", "30.00"], ["s3", "40.00", "10.00"], ["s4", "50.00", "40.00"]]),
        "분포 막대는 구상, 초고, 수정, 완성 차례이고 상태 없는 글만큼 바탕이 남는다",
    );
    a.eq(
        p.attr("ul.wbooks > li:not(.h) .wstack", "aria-label"),
        Some("구상 10 | 초고 30 | 수정 10 | 완성 40 | 상태 없음 10".to_owned()),
        "막대의 수는 이름으로 읽힌다",
    );
    a.eq(bars(&mut p, 1), json!([]), "상태가 없는 원고의 막대는 바탕뿐이다");
    let (bar, row) = (p.rect("ul.wbooks > li:not(.h) .wstack"), p.rect("ul.wbooks > li:not(.h)"));
    a.ok(bar.w >= 80.0 && bar.h >= 6.0, format!("막대가 보인다 {}x{}", bar.w, bar.h));
    let name = p.rect("ul.wbooks > li:not(.h) .n");
    a.ok(name.x + name.w <= bar.x && (bar.y - row.y).abs() < row.h, "넓은 화면은 이름과 막대가 한 줄이다");
    let fill = "getComputedStyle(document.querySelector('ul.wbooks .wstack .s4')).fill !== getComputedStyle(document.querySelector('ul.wbooks .wstack .t')).fill";
    a.eq(p.eval(fill), json!(true), "칠한 칸은 바탕과 색이 다르다");
    a.eq(p.count(".wlegend span"), 5, "색 풀이: 구상, 초고, 수정, 완성, 상태 없음");
    a.ok(p.visible("main form.pnew input[name=pname]"), "새 원고 만들기 칸은 그대로다");
    a.eq(
        p.eval("[...document.querySelectorAll('ul.wbooks > li[data-pid]')].map(li => li.dataset.pid + ' ' + li.querySelector('button[data-rv=archive]')?.getAttribute('aria-label'))"),
        json!(["8 등대지기 <1부> 보관", "7 유리 정원 보관", "9 빈 원고 보관"]),
        "줄마다 '보관' 단추가 있고 어느 원고인지 이름으로 읽힌다",
    );
    let put = p.rect("ul.wbooks > li:not(.h) .wrv button");
    a.ok(put.x + put.w <= row.x + row.w + 1.0 && put.x >= name.x + name.w, format!("단추는 줄 끝에 있다 {}x{}", put.w, put.h));
    a.eq(p.text("details.wshelf > summary"), "보관한 원고 1".to_owned(), "보관한 원고는 표에서 빠져 접힌 칸에 모인다");
    a.eq(p.eval("document.querySelector('details.wshelf').open"), json!(false), "접힌 칸은 닫혀 있다");
    p.eval("document.querySelector('details.wshelf').open = true");
    a.eq(
        p.eval("[...document.querySelectorAll('details.wshelf li[data-pid]')].map(li => [li.dataset.pid, li.querySelector('a').getAttribute('href'), li.querySelector('button[data-rv=resume]')?.innerText])"),
        json!([["10", "/write/10", "보관 해제"]]),
        "보관한 원고는 열어 볼 수 있고 '다시 꺼내기'가 있다",
    );
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    // 이 시험은 페이지와 해시 주소의 파일만 답한다. 그 밖의 파일(아이콘 등)을 못 받은 것은 오류로 세지 않는다
    a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "스크립트 오류가 없다");
    a.check(&mut c, "넓은 화면: 원고 진행표");
}

/// `/ms/daily?days=14` 의 원고 한 줄. `chars` 는 옛날부터 오늘까지 날마다 쓴 양이다.
fn wrote(id: i64, target: Value, chars: &[i64]) -> Value {
    let days: Vec<Value> = chars.iter().enumerate().map(|(i, n)| json!({"day": format!("2026-11-{:02}", i + 1), "chars": n})).collect();
    json!({"id": id, "target": target, "today": chars.last().copied().unwrap_or(0), "days": days})
}

/// 이름 아래에 오늘 쓴 양과 최근 14일 막대가 붙는다(072). 목표를 채운 날과 오늘은 색이 다르고, 쓰지 않은 날은 바닥 선이다.
/// 14일 동안 쓴 것도 목표도 없는 원고에는 없다. 좁은 화면에서도 넘치지 않는다.
#[test]
fn today_line_and_bars() {
    let daily = json!({"items": [
        wrote(8, json!(3000), &[0, 0, 1500, 0, 0, 0, 0, 0, 0, 0, 6000, 0, 40, 3200]),
        wrote(7, Value::Null, &[0; 14]),
        wrote(9, json!(1000), &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 500, 0]),
        wrote(30, json!(1000), &[5; 14])
    ]});
    let w = Web::start(routes().set("/ms/daily?days=14", daily));
    let mut c = Checks::new("browser_write_books.rs");
    let mut b = common::browser();
    let mut p = open(&mut b, View::new(1280, 800), w.body("/write"));
    let mut a = Asserts::default();
    let line = |p: &mut Page<'_>, n: usize| {
        p.eval(&format!(
            "(e => e && [e.firstChild.textContent, e.classList.contains('full'), e.querySelector('title').textContent])(document.querySelectorAll('ul.wbooks > li:not(.h)')[{n}].querySelector('.wtoday'))"
        ))
    };
    a.eq(line(&mut p, 0), json!(["오늘 3,200 / 3,000자", true, "최근 14일 10,740자"]), "목표를 채운 원고");
    a.eq(line(&mut p, 1), Value::Null, "쓴 것도 목표도 없는 원고에는 없다");
    a.eq(line(&mut p, 2), json!(["오늘 0 / 1,000자", false, "최근 14일 500자"]), "요약에 없는 원고에도 붙는다");
    let rects = p.eval(
        "[...document.querySelector('ul.wbooks > li:not(.h) .wspark').querySelectorAll('rect')].map(r => [r.getAttribute('class'), +r.getAttribute('x'), +r.getAttribute('y') + +r.getAttribute('height'), +r.getAttribute('height')])",
    );
    let rects = rects.as_array().cloned().unwrap_or_default();
    a.eq(rects.len(), 14, "하루에 막대 하나");
    a.eq(
        json!([rects[0], rects[2], rects[10], rects[12], rects[13]]),
        json!([["z", 0, 16, 1], ["", 12, 16, 4], ["full", 60, 16, 16], ["", 72, 16, 2], ["full", 78, 16, 8]]),
        "높이는 가장 많이 쓴 날에 맞추고(적어도 2), 쓰지 않은 날은 바닥 선, 목표를 채운 날은 색이 다르다",
    );
    let (name, spark) = (p.rect("ul.wbooks > li:not(.h) .n"), p.rect("ul.wbooks > li:not(.h) .wspark"));
    a.ok(
        spark.x >= name.x && spark.x + spark.w <= name.x + name.w + 1.0 && spark.h == 16.0,
        format!("막대는 이름 칸 안에 있다 {} {}", spark.w, spark.h),
    );
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    a.check(&mut c, "오늘 쓴 양과 14일 막대");
    drop(p);

    let mut p = open(&mut b, View::new(390, 760).phone(), w.body("/write"));
    let mut a = Asserts::default();
    let (name, today, stat) =
        (p.rect("ul.wbooks > li:not(.h) .n"), p.rect("ul.wbooks > li:not(.h) .wtoday"), p.rect("ul.wbooks > li:not(.h) .st"));
    a.ok(fits(&mut p), "폰에서도 넘치지 않는다");
    a.ok(today.x + today.w <= name.x + name.w + 1.0 && today.y + today.h <= stat.y + 1.0, "오늘 줄은 이름 칸 안, 수 줄 위에 있다");
    a.check(&mut c, "오늘 쓴 양: 좁은 화면");
}

#[test]
fn phone_stacks_each_book() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_write_books.rs");
    let mut b = common::browser();
    let mut p = open(&mut b, View::new(390, 760).phone(), w.body("/write"));
    let mut a = Asserts::default();
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    a.ok(!p.visible("ul.wbooks > li.h"), "좁은 화면에는 머리 줄이 없다");
    a.eq(
        cells(&mut p, 0),
        json!(["등대지기 <1부>", "이어 쓰기 > 45화 빈 배 & 밧줄", "91화", "412,380자", "목표 달성 58 / 91", "11/25"]),
        "머리 줄이 없으니 목표 칸이 제 이름을 단다",
    );
    let (name, day, stat, bar) = (
        p.rect("ul.wbooks > li:not(.h) .n"),
        p.rect("ul.wbooks > li:not(.h) .day"),
        p.rect("ul.wbooks > li:not(.h) .st"),
        p.rect("ul.wbooks > li:not(.h) .wstack"),
    );
    a.ok(name.x + name.w <= day.x + 1.0 && day.y < stat.y, format!("이름 옆에 고친 날 {} {}", name.x + name.w, day.x));
    a.ok(name.y + name.h <= stat.y + 1.0 && stat.y + stat.h <= bar.y + 1.0, "이름, 수, 막대 차례로 쌓인다");
    a.ok(bar.w >= 300.0, format!("막대는 줄 폭을 다 쓴다 {}", bar.w));
    a.eq(cells(&mut p, 2), json!(["빈 원고"]), "요약에 없는 원고는 이름만");
    a.eq(p.count(".wtoday, .wspark"), 0, "`/ms/daily` 가 없는 옛 API 에서는 오늘 줄이 없다");
    let put = p.rect("ul.wbooks > li:not(.h) .wrv button");
    a.ok(
        put.y < stat.y && put.x >= day.x + day.w - 1.0 && put.h >= 44.0,
        format!("'보관'은 첫 줄 끝에 있고 손가락으로 누를 만하다 {}x{}", put.w, put.h),
    );
    p.eval("document.querySelector('details.wshelf').open = true");
    let back = p.rect("details.wshelf button[data-rv=resume]");
    a.ok(back.h >= 44.0 && fits(&mut p), format!("'다시 꺼내기'도 누를 만하고 넘치지 않는다 {}", back.h));
    a.check(&mut c, "좁은 화면: 원고마다 여러 줄");
}

#[test]
fn old_api_shows_names_only() {
    let rows = routes().body("/projects?all=1");
    let gone = Web::start(board().set("/projects?all=1", rows).fail("/ms/books", 404, json!({"error": "not_found"})));
    let mut c = Checks::new("browser_write_books.rs");
    let mut b = common::browser();
    let mut p = open(&mut b, View::new(1280, 800), gone.body("/write"));
    let mut a = Asserts::default();
    a.eq(p.count("ul.wbooks"), 0, "요약이 없으면 진행표를 그리지 않는다");
    a.eq(
        p.eval("[...document.querySelectorAll('main ul.log > li a')].map(a => a.getAttribute('href') + ' ' + a.textContent)"),
        json!(["/write/7 유리 정원", "/write/8 등대지기 <1부>", "/write/9 빈 원고"]),
        "지금처럼 이름만 보인다",
    );
    a.eq(p.text("main .head .c"), "3".to_owned(), "원고 수는 그대로다");
    a.ok(p.visible("main form.pnew input[name=pname]"), "새 원고 만들기 칸이 있다");
    a.check(&mut c, "옛 API(/ms/books 404): 이름만");

    // 원고가 하나도 없으면 요약이 있어도 빈 말만 보인다
    let none = Web::start(board().set("/ms/books", json!({"items": []})));
    let main = none.main("/write");
    assert!(main.contains("원고가 아직 없어요") && !main.contains("wbooks"), "{main}");
}

/// 「보관」을 누르면 그 원고의 `archive` 를, 「다시 꺼내기」는 `resume` 을 한 번 보낸다.
#[test]
fn archive_and_resume_send_one_edit_each() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_write_books.rs");
    let mut b = common::browser();
    let sent = std::cell::RefCell::new(Vec::new());
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/write" => Answer::html(&w.body("/write"), ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            Answer::json(200, &json!({"ok": true}))
        }
        _ => Answer::Abort,
    });
    p.goto(URL);
    p.wait_shown("ul.wbooks .wrv button");
    let mut a = Asserts::default();
    p.eval("document.querySelector('ul.wbooks').dataset.before = 1");
    p.click("ul.wbooks > li[data-pid='7'] button[data-rv=archive]");
    p.until("보관 요청", |_| sent.borrow().len() == 1);
    // 저장한 뒤 본문을 다시 읽어 갈아 끼운다(refresh.js)
    p.wait_for("!document.querySelector('ul.wbooks[data-before]') && !!document.querySelector('details.wshelf button')");
    p.eval("document.querySelector('details.wshelf').open = true");
    p.click("details.wshelf li[data-pid='10'] button[data-rv=resume]");
    p.until("꺼내기 요청", |_| sent.borrow().len() == 2);
    a.eq(json!(*sent.borrow()), json!([{"op": "archive", "id": 7}, {"op": "resume", "id": 10}]), "누른 원고의 id 로 한 번씩 보낸다");
    a.check(&mut c, "보관과 다시 꺼내기");
}

/// 「완전 삭제」는 먼저 지울 수를 묻고, 제목을 똑같이 입력해야 본 수와 함께 지우기를 보낸다.
#[test]
fn purge_asks_for_the_title_first() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_write_books.rs");
    let mut b = common::browser();
    let sent = std::cell::RefCell::new(Vec::new());
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/write" => Answer::html(&w.body("/write"), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            let applied = got["apply"] == true;
            sent.borrow_mut().push(got);
            Answer::json(200, &json!({"applied": applied, "inside": 12, "kept": 3, "kept_sheets": 2}))
        }
        _ => Answer::Abort,
    });
    p.goto(URL);
    p.wait_shown("ul.wbooks .wrv button");
    let mut a = Asserts::default();
    a.eq(p.count("ul.wbooks [data-wipe]"), 0, "보관하지 않은 원고에는 '완전 삭제'가 없다");
    p.eval("document.querySelector('details.wshelf').open = true");
    let wipe = "details.wshelf li[data-pid='10'] .wipe";
    let put = p.rect(&format!("{wipe} button[data-wipe='ms-purge']"));
    a.ok(put.h >= 44.0 && fits(&mut p), format!("단추는 누를 만하고 넘치지 않는다 {}", put.h));
    p.click(&format!("{wipe} button[data-wipe='ms-purge']"));
    p.wait_shown(&format!("{wipe} .ask input.sure"));
    a.eq(json!(*sent.borrow()), json!([{"op": "ms-purge", "id": 10}]), "처음에는 미리 보기만 보낸다");
    let asked = p.text(&format!("{wipe} .ask"));
    a.ok(
        asked.contains("'접은 원고' 원고와 그 안의 글 12개를 완전히 지워요")
            && asked.contains("원고 밖에 놓인 3개(자료집 시트 2개)는 남아요")
            && asked.contains("되돌릴 수 없어요"),
        format!("지울 수와 남는 수를 말한다: {asked}"),
    );
    a.eq(
        p.eval(&format!("document.querySelector(\"{wipe} .ask button.bad\").disabled")),
        json!(true),
        "제목을 입력하기 전에는 누를 수 없다",
    );
    a.ok(fits(&mut p), "확인 창이 떠도 가로로 넘치지 않는다");
    p.eval(&format!(
        "(() => {{ const i = document.querySelector(\"{wipe} .ask input.sure\"); i.value = '접은 원고'; i.dispatchEvent(new Event('input', {{bubbles: true}})) }})()"
    ));
    a.eq(p.eval(&format!("document.querySelector(\"{wipe} .ask button.bad\").disabled")), json!(false), "제목이 같으면 풀린다");
    p.click(&format!("{wipe} .ask button.bad"));
    p.until("지우기 요청", |_| sent.borrow().len() == 2);
    a.eq(sent.borrow()[1].clone(), json!({"op": "ms-purge", "id": 10, "apply": true, "inside": 12}), "본 글 수와 함께 지우기를 보낸다");
    a.check(&mut c, "완전 삭제는 제목을 먼저 묻는다");
}
