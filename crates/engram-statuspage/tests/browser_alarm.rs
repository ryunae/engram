//! 장애 띠(2026-11-27). 백업 실패 같은 운영 문제는 맥 화면 알림으로만 떠서, 폰이나 아이패드로 쓰는 동안에는 몰랐다.
//! state 폴더에 열린 장애가 있으면 어느 화면이든 맨 위에 한 줄로 보이고, 누르면 시스템 화면으로 간다. 밖으로는 아무것도 보내지 않는다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

/// 줄이 둘 이상이면 가려진 줄도 마우스 올림(title)과 화면 읽기 글(aria-label)에 다 있다(D-7700).
const STRIP: &str = concat!(
    r#"<a class="alarm" href="/status" role="status" title="백업 장애"#,
    "\n",
    r#"내보내기 장애" aria-label="시스템 확인 필요: 백업 장애, 내보내기 장애"><b>시스템 확인 필요</b><span>백업 장애 외 1건</span></a>"#
);

#[test]
fn open_incident_shows_on_every_screen() {
    let w = Web::start(board());
    let state = w.opens().parent().unwrap().to_owned();
    std::fs::create_dir_all(&state).unwrap();
    // 문제가 없으면 띠도 없다
    assert!(!w.body("/").contains(r#"class="alarm""#));
    std::fs::write(
        state.join("incidents.tsv"),
        "2026-10-27T09:00:00+09:00\tbackup\tfail\t백업 실패 rc=1\n2026-10-27T09:01:00+09:00\texport\tfail\t내보내기 실패\n\
         2026-10-27T09:02:00+09:00\tpg-watchdog\tfail\t끊김\n2026-10-27T09:03:00+09:00\tpg-watchdog\tok\t돌아옴\n",
    )
    .unwrap();
    for path in ["/", "/tasks", "/notes", "/search?q=zz", "/no-such-page"] {
        let html = w.body(path);
        assert!(html.contains(&format!(r#"<main id="main">{STRIP}"#)), "{path}: {html}");
    }
    // 시스템 화면은 같은 내용을 자세히 적으므로 띠를 두지 않는다
    assert!(!w.body("/status").contains(r#"class="alarm""#));

    let html = w.body("/");
    let mut c = Checks::new("browser_alarm.rs");
    let mut b = common::browser();
    for (wide, high) in [(1280, 800), (390, 844)] {
        let view = if wide > 700 { View::new(wide, high) } else { View::new(wide, high).phone() };
        let mut opens: Vec<String> = Vec::new();
        let mut p = b.page(view, |r: &Req| {
            if !r.navigation {
                return Answer::Abort;
            }
            opens.push(r.path().to_owned());
            Answer::html(&html, "")
        });
        p.goto("http://engram.test/");
        p.wait_shown("a.alarm");
        let mut a = Asserts::default();
        let got = p.eval(
            r#"(() => { const s = document.querySelector('a.alarm'), r = s.getBoundingClientRect(), m = document.querySelector('main').getBoundingClientRect(), cs = getComputedStyle(s);
  const next = s.nextElementSibling.getBoundingClientRect();
  return {first: document.querySelector('main').firstElementChild === s, inside: r.left >= m.left - 1 && r.right <= m.right + 1, tall: r.height,
    band: cs.backgroundColor !== 'rgba(0, 0, 0, 0)', above: r.bottom <= next.top + 1, wide: document.documentElement.scrollWidth <= innerWidth,
    top: document.elementFromPoint(r.x + 20, r.y + r.height / 2)?.closest('a.alarm') === s}; })()"#,
        );
        a.eq((got["first"].clone(), got["above"].clone()), (json!(true), json!(true)), "본문 맨 위에 있고 다음 것과 겹치지 않는다");
        a.eq((got["inside"].clone(), got["wide"].clone()), (json!(true), json!(true)), "본문 폭 안에 들어가고 가로로 넘치지 않는다");
        a.eq((got["band"].clone(), got["top"].clone()), (json!(true), json!(true)), "색 띠이고 다른 것에 덮이지 않는다");
        if wide <= 700 {
            a.ok(got["tall"].as_f64().unwrap_or(0.0) >= 44.0, format!("띠는 44px 이상이다 {got}"));
        }
        p.click("a.alarm");
        p.until("시스템 화면으로 간다", |p| p.held() == 0 && p.eval("location.pathname").as_str() == Some("/status"));
        drop(p);
        a.eq(opens, vec!["/".to_owned(), "/status".to_owned()], "누르면 시스템 화면을 연다");
        a.check(&mut c, format!("장애 띠 {wide}px"));
    }
}

/// 토큰이 14일 안에 끊기면 장애 띠가 미리 알린다. 시스템 화면은 같은 내용을 상태 칸에 적는다(띠는 없다).
#[test]
fn token_about_to_end_shows_on_every_screen() {
    let tokens = json!([
        {"actor": "claude-code", "expires_at": "2026-12-05T03:00:00+00:00", "revoked_at": null},
        {"actor": "user", "expires_at": "2027-11-28T03:00:00+00:00", "revoked_at": null}
    ]);
    let status = common::with(&status(), json!({"overall": "주의", "tokens_soon": [{"actor": "claude-code", "days": 3}]}));
    let w = Web::with(board(), Opts { status, tokens: Some(tokens), ..Opts::default() });
    w.clock(Some("2026-12-02T12:00:00+09:00"));
    let strip = r#"<a class="alarm" href="/status" role="status"><b>시스템 확인 필요</b><span>토큰 만료 임박 1개</span></a>"#;
    for path in ["/", "/tasks"] {
        let html = w.body(path);
        assert!(html.contains(&format!(r#"<main id="main">{strip}"#)), "{path}: {html}");
    }
    let sys = w.body("/status");
    assert!(!sys.contains(r#"class="alarm""#));
    let row = r##"<li data-lv="warn"><span class="ib" role="img" aria-label="주의"><svg class="i" aria-hidden="true"><use href="#i-triangle-alert"/></svg></span><div><b>토큰</b> <span class="pill warn">주의</span><small>토큰 만료 확인 필요(claude-code 3일 남음) | "##;
    assert!(sys.contains(row), "{sys}");
    if let Ok(dir) = std::env::var("ALARM_SHOTS") {
        std::fs::write(format!("{dir}/home.html"), common::inlined(&w.body("/"))).unwrap();
        std::fs::write(format!("{dir}/status.html"), common::inlined(&sys)).unwrap();
    }
}

/// 폰 홈 화면 앱(viewport-fit=cover)의 위 안전 영역(D-7817). 스크롤한 글이 시계·배터리 줄 아래로 비치지 않고,
/// 노트 편집기에서도 장애 띠가 다른 화면처럼 양옆 여백을 두고 안전 영역 아래에 온다.
#[test]
fn phone_top_safe_area_is_covered_and_editor_strip_has_margins() {
    let w = Web::start(board());
    let state = w.opens().parent().unwrap().to_owned();
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("incidents.tsv"), "2026-10-27T09:00:00+09:00\tbackup\tfail\t백업 실패 rc=1\n").unwrap();
    let (list, editor) = (w.body("/notes"), w.body("/notes/new"));
    let mut c = Checks::new("browser_alarm.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 844).phone(), |r: &Req| match r.pathname() {
        "/notes" => Answer::html(&list, ""),
        "/notes/new" => Answer::html(&editor, ""),
        _ => Answer::Abort,
    });
    p.call("Emulation.setSafeAreaInsetsOverride", json!({"insets": {"top": 47, "bottom": 34}}));
    let mut a = Asserts::default();

    p.goto("http://engram.test/notes");
    p.wait_shown("a.alarm");
    let got = p.eval(
        r#"(() => { document.body.style.minHeight = '3000px'; scrollTo(0, 400);
  const s = getComputedStyle(document.body, '::before'), at = document.elementFromPoint(195, 20);
  return {tall: s.height, fixed: s.position, top: at === document.body || at === document.documentElement, scrolled: scrollY > 0}; })()"#,
    );
    a.eq(got, json!({"tall": "47px", "fixed": "fixed", "top": true, "scrolled": true}), "스크롤해도 안전 영역은 바탕이 덮는다");

    p.goto("http://engram.test/notes/new");
    p.wait_shown("a.alarm");
    let got = p.eval(
        r#"(() => { const s = document.querySelector('a.alarm').getBoundingClientRect(), bar = document.querySelector('form.ned>.nbar');
  return {left: s.left >= 15, right: innerWidth - s.right >= 15, below: s.top >= 47, barPad: getComputedStyle(bar).paddingTop}; })()"#,
    );
    a.eq(
        got,
        json!({"left": true, "right": true, "below": true, "barPad": "8px"}),
        "편집기 띠는 양옆 여백, 안전 영역 아래, 막대는 안전 영역을 두 번 두지 않는다",
    );
    drop(p);
    a.check(&mut c, "위 안전 영역 390px");
}
