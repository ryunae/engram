//! 가짜 API 를 두고 화면(실행 파일)을 띄워 오늘·할 일·프로젝트·상태 화면을 본다.
//!
//! `Abandoned` 는 상태 파일을 이름 있는 관(fifo)으로 주고 화면 로그를 읽는다.

mod common;

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::fd::AsRawFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use common::pages::*;
use common::{Screen, ascii_json, log, with};
use engram_testkit::{Tmp, Value, json};

/// `re.findall(r"<form[^>]*>", body)`.
fn forms(body: &str) -> Vec<String> {
    caps(body, "<form", ">").iter().map(|x| format!("<form{x}>")).collect()
}

/// `re.search(r"@media \(prefers-color-scheme:dark\)\{:root\{([^}]*)\}\}", body)[1]`.
fn dark_root(body: &str) -> Option<&str> {
    let a = "@media (prefers-color-scheme:dark){:root{";
    body.match_indices(a).find_map(|(i, _)| {
        let rest = &body[i + a.len()..];
        let j = rest.find('}')?;
        rest[j..].starts_with("}}").then(|| &rest[..j])
    })
}

/// `limits.trim_view` 의 이 시험 몫: 300자를 넘는 `summary` 를 자르고 `summary_cut` 을 단다.
fn trim_view(v: Value) -> Value {
    let s = v["summary"].as_str().unwrap_or("");
    if s.chars().count() <= 300 {
        return v;
    }
    with(&v, json!({"summary": s.chars().take(300).collect::<String>(), "summary_cut": true}))
}

fn notes_without_retro() -> Vec<Value> {
    today()["notes"].as_array().unwrap().iter().filter(|n| !n["tags"].as_array().unwrap().contains(&json!("회고"))).cloned().collect()
}

#[test]
fn test_today_sections_in_order() {
    let site = Site::start(put(full(), "/day?date=2026-10-27", with(&today(), json!({"notes": notes_without_retro()}))));
    assert_in(&site.get("/").1, r#"<p class="f">백업 10/27 21:00 | 복원 점검 10/27 03:00 통과"#);
    // 그날 변경 기록은 일간 오른쪽 열 끝에 접혀 있다(예전 /day 페이지에서 옮김). 회고 말고는 노트 카드와 저널을 옮기지 않았다
    let (code, body) = site.get("/?at=2026-10-27");
    assert_eq!(code, 200);
    let side = body.split(r#"<div class="stack side">"#).nth(1).unwrap();
    assert_in(side, r#"<section class="card changes"><details id="changes"><summary>변경 기록 <span class="m">57개</span></summary>"#);
    assert_not_in(&body, "<h3>안 끝난 일</h3>");
    assert_not_in(&body, r#"class="md""#);
    assert_in(&body, "57개 중 최근 2개");
    // 칸 모양이고 줄마다 이름표가 붙는다. 봇이 내 말로 넣은 원문도 그 봇의 이름표만 단다(「내가 시킴」은 줄마다 달지 않는다)
    assert_in_order(
        side,
        &[
            r#"<span class="tm">21:05</span>"#,
            "완료한 일</a>",
            r#"<span class="prop">claude-code</span>"#,
            r#"<span class="tm">20:58</span>"#,
            "끝냈어",
            r#"<span class="prop">mybot</span>"#,
        ],
    );
    assert_not_in(side, "내가 시킴");
}

#[test]
fn test_project_note_rows_have_no_body() {
    let cut = with(&said(), json!({"body": "앞 300자만 온 메모", "body_cut": true, "day": "2026-10-27"}));
    let site = Site::start(put(full(), "/project?id=2", with(&project(), json!({"notes": [cut]}))));
    // 프로젝트 화면의 노트 줄은 제목 한 줄이다. 잘린 본문의 「...」 표시는 mdhtml 시험(test_cut_urls)이 본다
    let body = site.get("/project/2").1;
    assert_in(&body, r#"<li class="wrow"><span class="wt"><a href="/item/42">회고</a></span>"#);
    assert_not_in(&body, "앞 300자만 온 메모");
}

#[test]
fn test_task_lists_use_glyphs_not_numbers() {
    let tasks: Vec<Value> =
        today()["tasks"].as_array().unwrap().iter().zip([8, 2, 5, 1, 9]).map(|(t, n)| with(t, json!({"no": n}))).collect();
    let site = Site::start(put(full(), today_api(), with(&today(), json!({"tasks": tasks}))));
    {
        let path = "/tasks";
        let body = site.get(path).1;
        assert!(!body.contains("<ol") && !body.contains("<li value="), "{path}");
        assert_in_order(
            &body,
            &[
                r#"data-id="20""#,
                r#"data-id="12""#,
                r#"data-id="13""#,
                r#"data-id="7""#,
                r#"<details id="done"><summary>완료 1</summary>"#,
                r#"data-id="14""#,
            ],
        );
        assert_in(
            &body,
            &format!(
                r#"<li class="done" data-id="14" tabindex="0">{TICK_REOPEN}<span>완료한 일</span><span class="badge">완료 21:05 | claude-code</span></li>"#
            ),
        );
        assert_in(
            &body,
            &format!(
                r#"<li class="open" data-id="13" tabindex="0">{TICK_DONE}<span>막힌 일&ensp;<span class="pj">engram</span></span><span class="badge"><span class="state blocked">막힘</span></span></li>"#
            ),
        );
        assert_in(
            &body,
            &format!(
                r#"<li class="carried" data-id="20" tabindex="0">{TICK_DONE}<span>밀린 일</span><span class="badge">10/25부터</span></li>"#
            ),
        );
    }
    let body = site.get("/project/2").1;
    assert!(!body.contains("<ol") && !body.contains("<li value="));
    assert_in(
        &body,
        &format!(r#"<li class="open" data-id="7" tabindex="0">{TICK_DONE}<span>가계부</span><span class="badge">10/27</span></li>"#),
    );
    assert_in(
        &body,
        &format!(r#"<li class="done" data-id="9" tabindex="0">{TICK_REOPEN}<span>끝</span><span class="badge">10/27</span></li>"#),
    );
}

#[test]
fn test_values_are_escaped() {
    let site = Site::start(full());
    let body = site.get("/tasks").1;
    assert_in(&body, "가계부 &lt;script&gt;");
    assert_eq!(body.matches("<script").count(), 2); // 머리의 움직임 글(motion.js)과 그 화면의 글
}

/// 서울은 자정을 넘겼고 기기(로스앤젤레스)는 아직 전날이다. 대시보드와 할 일 화면이 같은 날을 「오늘」로 쓴다.
#[test]
fn test_tasks_today_is_the_device_day_like_the_dashboard() {
    let seoul = "2026-10-27";
    // API 는 서울 시각으로 답한다: 기간 답의 `today` 는 27일이다
    let api = ["2026-10-26", seoul].iter().fold(full(), |r, d| put(r, format!("/period?from={d}&to={d}"), period(d, None, Some(seoul))));
    let site = Site::start(api);
    site.clock("2026-10-27T00:30:00+09:00");
    // 새 할 일이 들어갈 날(추가 칸의 `data-day`)이 그 화면의 「오늘」이다
    let today_on = |path: &str, headers: &[(&str, &str)]| {
        let (code, body) = site.get_with(path, true, "GET", headers);
        assert_eq!(code, 200, "{path}");
        caps(&body, r#"<form class="add fields" data-day=""#, r#"""#)
            .first()
            .unwrap_or_else(|| panic!("{path}: 추가 칸이 없다"))
            .to_string()
    };
    let away = [("Cookie", "ez=America/Los_Angeles~-480")];
    assert_eq!((today_on("/", &away), today_on("/tasks", &away)), ("2026-10-26".to_owned(), "2026-10-26".to_owned()));
    // 쿠키가 없으면 둘 다 서울 날짜다
    assert_eq!((today_on("/", &[]), today_on("/tasks", &[])), (seoul.to_owned(), seoul.to_owned()));
}

#[test]
fn test_past_day_and_project() {
    let site = Site::start(full());
    // /day/<날짜> 는 그날 일간으로 넘긴다. 없는 날짜는 404
    assert_eq!(site.redirect("/day/2026-10-26", true), (302, "/?view=day&at=2026-10-26".to_owned()));
    let (code, body) = site.get("/?at=2026-10-26");
    assert_eq!(code, 200);
    assert_in(&body, "<h1>10월 26일 월요일</h1>");
    assert_not_in(&body, r#"<details id="changes">"#); // 변경 기록이 없는 날은 그 칸이 없다
    assert_eq!(site.get("/day/2026-02-30").0, 404);
    let (code, body) = site.get(PAGES[2]);
    assert_eq!(code, 200);
    assert_in_order(
        &body,
        &[
            r#"<h1 class="ttl" tabindex="0" role="button" aria-label="이름 수정">가계 부</h1>"#,
            r#"<h2>할 일 <span class="c">남음 2</span></h2>"#,
            "가계부",
            r#"<span>영수증</span><span></span>"#,
            r#"<details id="closed"><summary>완료 1 | 취소 0</summary>"#,
            "<span>끝</span>",
        ],
    );
    assert_in(&body, r#"href="/projects" class="on""#);
    assert_not_in(body.split(r#"<main id="main">"#).next().unwrap(), r#"href="/day/"#);
}

#[test]
fn test_dark_mode_sets_background_and_text() {
    let site = Site::start(full());
    for path in PAGES {
        let body = common::inlined(&site.get(path).1);
        let dark = dark_root(&body).unwrap_or_else(|| panic!("{path}"));
        assert_in(dark, "--bg-pane:");
        assert_in(dark, "--ink:");
        assert_in(&body, "html,body{margin:0;background:var(--bg-pane);color:var(--text-1)}");
    }
}

#[test]
fn test_tailnet_handle_has_no_form() {
    let site = Site::start(full());
    assert_in(&site.get("/status").1, r#"<form method="post" action="/restore-check">"#);
    let nd = now_day();
    let add =
        format!(r#"<form class="add fields" data-day="{nd}" data-today="{nd}" data-names="[&quot;engram&quot;, &quot;가계 부&quot;]">"#);
    for path in PAGES {
        let (code, body) = site.get_with(path, false, "GET", &[]);
        assert_eq!(code, 200, "{path}");
        let ev = format!(r#"<form class="evadd fields" data-day="{nd}" data-today="{nd}">"#);
        let want: Vec<String> = match path {
            "/" => vec![
                r#"<form method="get" action="/search">"#.into(),
                r#"<form class="note quick fields" data-tag="메모">"#.into(),
                add.clone(),
                ev,
                format!(r#"<form class="many fields" data-day="{nd}" data-today="{nd}">"#),
                EDITOR_FORM.into(),
            ],
            "/project/2" => vec![
                r#"<form class="pedit fields" data-id="2" data-version="1">"#.into(),
                project_add(),
                r#"<form class="log fields" data-id="2">"#.into(),
                EDITOR_FORM.into(),
            ],
            "/tasks" => vec![add.replace(&nd, "2026-10-27"), EDITOR_FORM.into()],
            _ => vec![EDITOR_FORM.into()],
        };
        let mut want = want;
        want.insert(0, r#"<form class="nfind" method="get" action="/search" role="search">"#.into()); // 옆 메뉴 검색 칸은 화면마다 있다
        assert_eq!(forms(&body), want, "{path}");
    }
    assert_eq!(site.get_with("/restore-check", false, "POST", &[]).0, 403);
}

#[test]
fn test_tailnet_handle_takes_only_bound_address_and_allowed_names() {
    let site = Site::start(full());
    let refused = site.get_with("/", true, "GET", &[("Host", EVIL)]);
    for host in [EVIL.to_owned(), "localhost".into(), tailnet_ip()] {
        assert_eq!(site.get_with("/", false, "GET", &[("Host", &host)]), refused, "{host}");
    }
    assert_eq!(site.get_with("/", false, "GET", &[("Origin", &format!("http://{EVIL}"))]), refused);
    for host in ["127.0.0.1".to_owned(), format!("127.0.0.1:{}", site.screen.tailnet), MAGICDNS.into(), format!("{MAGICDNS}:8766")] {
        assert_eq!(site.get_with("/", false, "GET", &[("Host", &host)]).0, 200, "{host}");
    }
}

#[test]
fn test_trailing_space_in_host_is_refused() {
    // 머리글 값 끝 공백은 남아서 이름이 맞지 않는다. 탭은 urlsplit 이 지워서 통과한다
    let site = Site::start(full());
    for local in [true, false] {
        assert_eq!(site.get_with("/", local, "GET", &[("Host", "127.0.0.1 ")]).0, 403, "{local}");
    }
}

/// `RLIMIT_NOFILE` 을 4096(상한이 낮으면 상한)까지 올린다. 띄울 화면도 물려받는다.
/// ponytail: 끝나도 되돌리지 않는다. 같은 프로세스의 다른 시험이 연결을 열고 있을 수 있어 올린 채 둔다
fn raise_nofile() {
    // SAFETY: 넘긴 칸에만 쓰고 읽는다
    unsafe {
        let mut r = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        assert_eq!(libc::getrlimit(libc::RLIMIT_NOFILE, &mut r), 0);
        let want = if r.rlim_max == libc::RLIM_INFINITY { 4096 } else { r.rlim_max.min(4096) };
        r.rlim_cur = r.rlim_cur.max(want);
        assert_eq!(libc::setrlimit(libc::RLIMIT_NOFILE, &r), 0);
    }
}

#[test]
fn test_slow_tailnet_guests_do_not_stall_the_local_screen() {
    // 본문을 보내지 않는 tailnet 손님이 많아도 127.0.0.1 화면은 바로 답한다
    raise_nofile();
    let site = Site::start(full());
    let mut held = Vec::new();
    for _ in 0..600 {
        let mut s = TcpStream::connect(("127.0.0.1", site.screen.tailnet)).unwrap();
        s.write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 10\r\n\r\n").unwrap();
        held.push(s);
    }
    std::thread::sleep(Duration::from_millis(500));
    let began = Instant::now();
    assert_eq!(site.fetch("/favicon.ico").status, 200);
    assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
}

#[test]
fn test_local_handle_refuses_foreign_host() {
    let site = Site::start(full());
    for path in PAGES {
        assert_eq!(site.get_with(path, true, "GET", &[("Host", EVIL)]).0, 403, "{path}");
        assert_eq!(site.get_with(path, true, "GET", &[("Origin", &format!("http://{EVIL}"))]).0, 403, "{path}");
    }
    assert_eq!(site.get_with("/", true, "GET", &[("Host", MAGICDNS)]).0, 403);
}

#[test]
fn test_empty_db() {
    let site = Site::start(empty());
    for path in ["/", "/?at=2026-10-26", "/project/1"] {
        let (code, body) = site.get(path);
        assert_eq!(code, 200, "{path}");
        assert!(!body.contains("지난 날"), "{path}");
    }
    assert_eq!(site.get("/status").0, 200);
    let body = site.get("/?at=2026-10-26").1;
    let side = body.split(r#"<div class="stack side">"#).nth(1).unwrap();
    assert_not_in(side, r#"<details id="changes">"#); // 변경 기록이 없는 날은 그 칸이 없다
}

fn inbox_with_one() -> Value {
    with(&empty_inbox(), json!({"todo": [item(5, "소속 없는 일", json!({"project": null}))]}))
}

#[test]
fn test_no_project_page() {
    let rows = json!([
        listed_row(json!(1), "engram", json!({"todo": 1})),
        with(&listed_row(Value::Null, "(없음)", json!({"todo": 1})), json!({"subkind": null}))
    ]);
    let site = Site::start(put(put(full(), "/projects", rows), INBOX_API, inbox_with_one()));
    assert_eq!(site.redirect("/project/%28%EC%97%86%EC%9D%8C%29", true), (302, "/inbox".to_owned()));
    let (code, body) = site.get("/inbox");
    assert_eq!(code, 200);
    assert_in_order(&body, &["<h1>인박스</h1>", "소속 없는 일"]);
    assert_in(&body, r#"href="/inbox" class="on""#);
}

#[test]
fn test_unknown_project_page_is_404() {
    let site = Site::start(put_err(full(), "/resolve?name=%EC%97%86%EC%9D%8C", 409, json!({"error": "unknown_project", "candidates": []})));
    let (code, body) = site.get("/project/%EC%97%86%EC%9D%8C");
    assert_eq!(code, 404);
    assert_in(&body, "없는 페이지예요");
}

#[test]
fn test_project_page_sections() {
    let repo = with(
        &head(3, "엔그램 저장소"),
        json!({"subkind": "repo", "type": "dev", "status": "운영중", "stage": "진행중",
        "due": "2026-12-31", "summary": "기록 DB", "aliases": ["engram-repo", "엔그"],
        "parent": {"id": 1, "name": "engram", "subkind": "project"},
        "children": [{"id": 4, "name": "화면", "subkind": "repo", "status": "계획중", "stage": "계획중"}]}),
    );
    let links = json!({"out": [{"id": 5, "kind": "parent", "label": "부모", "props": {},
                                "item": {"id": 1, "kind": "project", "title": "engram", "status": "진행중"}}],
                       "in": [{"id": 6, "kind": "source", "label": "파생", "props": {},
                               "item": {"id": 30, "kind": "note", "title": "회의 메모", "status": "active"}},
                              {"id": 7, "kind": "related", "label": "관련", "props": {},
                               "item": {"id": 31, "kind": "note", "title": "취소한 메모", "status": "cancelled"}}]});
    let note = item(20, "설계 메모", json!({"kind": "note", "status": "active", "project": "엔그램 저장소"}));
    let log = item(21, "오늘 한 일", json!({"kind": "note", "status": "active", "project": "엔그램 저장소", "tags": ["작업일지"]}));
    let p3 = with(
        &page(3, "엔그램 저장소", json!({"todo": [item(22, "011 올리기", json!({"project": "엔그램 저장소"}))]})),
        json!({"project": repo, "notes": [note], "journal": [log], "links": links}),
    );
    let site = Site::start(put(put(full(), "/project?id=3", p3), "/changes?id=3&limit=20", json!([])));
    let (code, body) = site.get("/project/3");
    assert_eq!(code, 200);
    let main = cut(body.split(r#"<main id="main">"#).nth(1).unwrap(), "<", ">");
    assert_in_order(
        &main,
        &[
            "엔그램 저장소",
            "종류 저장소 | 양식 dev",
            "상태 운영중 (진행중)",
            "마감 12/31(목)",
            "요약 기록 DB",
            "별칭 engram-repo, 엔그",
            "상위 프로젝트 engram",
            "하위 화면 계획중",
            "할 일 남음 1",
            "011 올리기",
            "노트 1",
            "설계 메모10/27",
            "최근 작업일지",
            "오늘 한 일10/27mybot",
            "연결 2",
            "부모 -&gt; engram 프로젝트",
            "파생 &lt;- 회의 메모 메모",
        ],
    );
    assert_not_in(&body, "취소한 메모");
    assert_in(&body, r#"상위 프로젝트</span> <a href="/project/1">engram</a>"#);
    assert_in(&body, r#"<a href="/project/4">화면</a>"#);
    assert_in(&body, r#"부모 -&gt; <a href="/project/1">engram</a>"#);
}

#[test]
fn test_project_summary_marks_cut() {
    let long = (("요".repeat(400)), format!(r#"<span class="body">{}...</span>"#, "요".repeat(300)));
    let short = ("짧은 요약".to_owned(), r#"<button type="button" class="val">짧은 요약</button>"#.to_owned());
    for (summary, shown) in [long, short] {
        let project = trim_view(with(&head(3, "엔그램 저장소"), json!({"summary": summary})));
        let p3 = with(&page(3, "엔그램 저장소", json!({})), json!({"project": project}));
        let site = Site::start(put(put(full(), "/project?id=3", p3), "/changes?id=3&limit=20", json!([])));
        assert_in(&site.get("/project/3").1, &format!("<label>요약 {shown}"));
    }
}

#[test]
fn test_old_name_url_redirects() {
    let r = put_err(full(), "/resolve?name=%EB%AA%A8%EB%A6%84", 409, json!({"error": "unknown_project", "candidates": []}));
    let site = Site::start(put(r, INBOX_API, inbox_with_one()));
    for local in [true, false] {
        assert_eq!(site.redirect("/project/%EA%B0%80%EA%B3%84%20%EB%B6%80", local), (302, "/project/2".to_owned()), "{local}");
        assert_eq!(site.redirect("/project/%28%EC%97%86%EC%9D%8C%29", local), (302, "/inbox".to_owned()), "{local}");
        assert_eq!(site.get_with("/project/%EB%AA%A8%EB%A6%84", local, "GET", &[]).0, 404);
    }
}

#[test]
fn test_tailnet_project_page_has_no_form() {
    let site = Site::start(full());
    let (code, body) = site.get_with("/project/2", false, "GET", &[]);
    assert_eq!(code, 200);
    assert_in(&body, r#"<h1 class="ttl" tabindex="0" role="button" aria-label="이름 수정">가계 부</h1>"#);
    assert_in(&body, r#"<label class="ttl" hidden>이름 "#); // 「정보」의 이름 줄은 숨겨 둔다(큰 제목이 대신 눌린다)
    let mut outside = cut(&body, r#"<template id="editor">"#, "</template>");
    outside = cut(&outside, r#"<button type="button" class="tick""#, "</button>");
    outside = cut(&outside, r#"<form class="nfind""#, "</form>"); // 옆 메뉴 검색 칸(GET)
    outside = cut(&outside, r#"<button type="button" class="gobtn""#, "</button>"); // 아래 탭의 「찾기」(빠른 열기, 읽기만)
    for cls in ["log", "pedit", "add"] {
        outside = cut(&outside, &format!(r#"<form class="{cls} fields""#), "</form>"); // 고치기 길의 작업일지·고치기·할 일 추가 칸
    }
    outside = cut(&outside, r#"<div class="wipe""#, r#"<div class="ask" hidden></div><p class="said" role="status"></p></div>"#);
    for tag in ["<form", "<button", "<input", r#"method="post""#] {
        assert_not_in(&outside, tag);
    }
    assert_not_in(&body, r#"method="post""#);
}

#[test]
fn test_change_lines_hide_import_snapshot_props() {
    let snap = json!({"가져온 제목": "회의 메모", "가져온 태그": ["메모"], "가져온 날짜": "2026-10-27", "가져온 프로젝트": 2});
    let change = |v: i64, changes: Value| {
        json!({"type": "event", "received_at": "2026-10-27T21:05:00+09:00", "occurred_at": TS, "actor": "mybot",
        "item_id": 42, "kind": "note", "title": "회의 메모", "version": v, "document_id": null, "changes": changes})
    };
    let rows = json!([
        change(3, json!({"title": "회의 메모", "props": snap})),
        change(4, json!({"props": snap})),
        change(5, json!({"props": with(&snap, json!({"중요도": "높음"}))})),
        change(6, json!({"props": {"중요도": "낮음"}}))
    ]);
    let site = Site::start(put(full(), "/day?date=2026-10-27", with(&today(), json!({"changes": rows, "changes_total": 4}))));
    let body = site.get("/?at=2026-10-27").1;
    let block = body.split(r#"<details id="changes">"#).nth(1).unwrap().split("</details>").next().unwrap();
    let lines = caps(block, r#"<span class="meta">"#, "</span></li>");
    // 가져오기가 적어 둔 스냅숏 칸은 어느 줄에도 안 보이고, 사람이 바꾼 칸만 딱지로 보인다
    assert_eq!(
        lines[..2],
        [
            r#"<span class="prop">mybot</span><span class="prop">제목 수정</span><span class="ref">42 | v3</span>"#,
            r#"<span class="prop">mybot</span><span class="ref">42 | v4</span>"#
        ]
    );
    assert_in(lines[2], "중요도 높음");
    assert_in(lines[3], "중요도 낮음");
    assert_not_in(block, "가져온");
}

#[test]
fn test_api_down_keeps_status_page() {
    let site = Site::with(full(), Opts { api_up: false, ..Opts::default() });
    let (code, body) = site.get("/");
    assert_eq!(code, 502);
    assert_in(&body, "Engram에 연결할 수 없어요");
    let (code, body) = site.get("/status");
    assert_eq!(code, 200);
    assert_not_in(&body, "hpill ok");
}

// ---- Abandoned ----

/// 이름 있는 관을 상태 파일로 준다. 실행 파일이 읽기 시작해야 열리니 그때 `status` 를 돌린다.
/// `status` 의 `Err` 는 관에 쓰는 예외 글이다.
fn logged(status: impl FnOnce() -> Result<Value, String> + Send + 'static, leave: impl FnOnce(TcpStream)) -> String {
    let work = Tmp::new("abandoned");
    let (fifo, err) = (work.join("status"), work.join("stderr"));
    let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    // SAFETY: 살아 있는 C 글자 경로 하나를 넘긴다
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    let s = |v: &str| toml::Value::String(v.to_owned());
    let raw = toml::Table::from_iter([
        ("engram_url".to_owned(), s("http://127.0.0.1:9")),
        ("engram_allowed_hosts".to_owned(), toml::Value::Array(Vec::new())),
    ]);
    let screen = Screen::start(&raw, None, &err, &[("ENGRAM_TEST_STATUS", &fifo)]);
    let (tx, rx) = mpsc::channel();
    let path = fifo.clone();
    std::thread::spawn(move || {
        let mut f = OpenOptions::new().write(true).open(&path).unwrap();
        let text = match status() {
            Ok(v) => ascii_json(&v),
            Err(why) => ascii_json(&json!(why)),
        };
        let _ = f.write_all(text.as_bytes());
        drop(f);
        let _ = tx.send(());
    });
    let mut s = TcpStream::connect(("127.0.0.1", screen.local)).unwrap();
    s.write_all(b"GET /status HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
    leave(s);
    let _ = rx.recv_timeout(Duration::from_secs(10)); // 관에 쓰는 쪽을 10초까지 기다린다
    std::thread::sleep(Duration::from_millis(200)); // 끊긴 손님에게 쓰다 실패할 시간
    log(&err)
}

#[test]
fn test_client_that_leaves_is_not_logged() {
    let (asked, wait) = mpsc::channel();
    let slow = move || {
        asked.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        Ok(status())
    };
    let leave = move |s: TcpStream| {
        wait.recv_timeout(Duration::from_secs(10)).expect("상태를 읽기 시작하지 않음");
        let l = libc::linger { l_onoff: 1, l_linger: 0 };
        // SAFETY: 열린 소켓 번호와 살아 있는 linger 칸을 넘긴다
        let ok = unsafe {
            libc::setsockopt(
                s.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_LINGER,
                (&raw const l).cast(),
                size_of::<libc::linger>() as libc::socklen_t,
            )
        };
        assert_eq!(ok, 0);
        drop(s);
    };
    assert_eq!(logged(slow, leave), "");
}

#[test]
fn test_other_errors_still_logged() {
    let got = logged(
        || Err("RuntimeError: 상태 읽기 실패".to_owned()),
        |mut s| {
            let _ = s.read(&mut [0u8; 1]);
        },
    );
    assert_in(&got, "RuntimeError: 상태 읽기 실패");
}
