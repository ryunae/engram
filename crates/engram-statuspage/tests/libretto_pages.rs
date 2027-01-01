//! 리베레토 연결(모듈 libretto)의 옛 화면(2026-12-29, 새 화면에서 옮김): `/libretto`(연결 켜기·끄기, 손볼 글, 나온 글, 보낸 글),
//! `/libretto/send/<노트>`(보낼 글 확인, 고친 글 다시 보내기), `/libretto/sends/<줄>`(보낸 글), 노트 곁 칸의 리베레토 칸
//! (`/libretto/side`), 동작 손잡이(`POST /libretto/act`). 가짜 API 를 두고 화면(실행 파일)을 띄워 HTTP 로 본다.
//! 127.0.0.1 쪽 포트는 주인 기기, tailnet 쪽 포트는 기기를 못 알아본 곳(주인 아님)이다.

mod common;

use common::board::*;
use common::libretto::*;
use engram_testkit::{Value, json};

/// 메뉴에서 리베레토가 지금 화면이다(아래 화면에서도).
#[track_caller]
fn nav_on(body: &str) {
    has(body, format!(r#"<a href="/libretto" class="on" aria-current="page">{}리베레토</a>"#, icon("send")));
}

#[test]
fn libretto_home_shows_the_switch_and_what_needs_a_hand() {
    let w = Web::start(routes());
    // 시험 자료의 때(고친 때 12/29 09:00 KST)가 「오늘」인 날로 화면 시계를 묶는다. 화면은 오늘이면 시각만, 지난 날이면 월/일을 붙인다
    w.clock(Some("2026-12-29T12:00:00+09:00"));
    let (code, body) = w.get("/libretto");
    assert_eq!(code, 200, "{body}");
    nav_on(&body);
    let main = main_of(&body);
    has(&main, r#"<div class="head"><h1>리베레토</h1></div>"#);
    has(&main, r#"<button type="button" data-lib="switch" data-on="false">연결 끄기</button>"#);
    in_order(&main, &["확인할 글 <span", "공개한 글 <span"]);
    // 보낸 글이 모두 리베레토 글 목록에 있으면 「보낸 글」 구역은 없다(나온 글에 있다)
    hasnt(&main, "보낸 글 <span");
    // 멈춘 보내기, 보낸 뒤 고친 노트, 리베레토에서 마무리할 초안이 손볼 글에 있다. 줄 전체가 링크다
    has(
        &main,
        r#"<a class="lr" href="/libretto/sends/9" rel="noreferrer"><span class="lt">멈춘 노트 <span class="state blocked">멈춤</span></span>"#,
    );
    has(
        &main,
        r#"<a class="lr" href="/libretto/send/43" rel="noreferrer"><span class="lt">보낸 노트 <span class="state decision">보낸 뒤 수정함</span></span><small>공개 | 09:00 수정</small>"#,
    );
    has(&main, r#"href="https://lib.example/admin/x""#);
    has(&main, r#"href="https://lib.example/p/d7""#);
    // 1분 새로 고침 때 같은 줄이 제자리를 찾는 열쇠
    has(&main, r#"<li data-move="lib:send:9">"#);
    // 동작 스크립트를 싣는다
    has(&body, r#"<script src="/a/libretto."#);
    let seen = w.seen();
    for p in [
        "/libretto",
        "/libretto/sends?open=1&limit=51",
        "/libretto/sends?limit=100",
        "/libretto/posts?fresh=1",
        "/libretto/resends?limit=51",
    ] {
        assert!(seen.iter().any(|s| s == p), "{p} 를 안 읽음: {seen:?}");
    }
}

#[test]
fn libretto_off_reads_only_the_switch() {
    let w = Web::start(routes().set("/libretto", state(false)));
    let main = w.main("/libretto");
    has(&main, r#"<span class="hpill m">꺼짐</span>"#);
    has(&main, r#"<button type="button" class="pri" data-lib="switch" data-on="true">연결 켜기</button>"#);
    hasnt(&main, "확인할 글");
    assert!(!w.seen().iter().any(|s| s.starts_with("/libretto/")), "{:?}", w.seen());
}

#[test]
fn libretto_is_only_on_the_owner_device() {
    let w = Web::start(routes());
    let (code, body) = w.get_on("/libretto", false);
    assert_eq!(code, 403);
    has(main_of(&body), "리베레토 연결은 소유자 기기에서만 열려요.");
    let (code, body) = w.get_on("/libretto/send/42", false);
    assert_eq!(code, 403, "{body}");
    assert!(!w.seen().iter().any(|s| s.starts_with("/libretto")), "주인이 아니면 API 를 부르지 않는다: {:?}", w.seen());
    let (code, side) = w.get_on("/libretto/side?item=42", false);
    assert_eq!((code, side.as_str()), (200, r#"{"html": ""}"#));
    let port = w.port(false);
    let (code, got) = common::send(port, "POST", "/libretto/act", Some(br#"{"op": "switch", "on": false}"#), &EDIT);
    assert_eq!(code, 403, "{got}");
    assert!(!w.seen().iter().any(|s| s.starts_with("/libretto")), "{:?}", w.seen());
}

#[test]
fn libretto_without_the_owner_token_says_so() {
    let w = Web::start(routes().fail("/libretto", 401, json!({"error": "token_required"})));
    let (code, body) = w.get("/libretto");
    assert_eq!(code, 403);
    has(main_of(&body), "리베레토 연결을 읽으려면 소유자 토큰이 필요해요.");
}

#[test]
fn libretto_check_and_sent_pages() {
    let w = Web::start(routes());
    let (code, body) = w.get("/libretto/send/42");
    assert_eq!(code, 200, "{body}");
    has(&body, "<title>보낼 글 확인 - Engram</title>");
    nav_on(&body);
    let main = main_of(&body);
    has(&main, r#"<a href="/libretto">리베레토</a><span class="m">&gt;</span><a href="/item/42">보낼 노트</a>"#);
    has(&main, format!(r#"data-lib="send" data-item="42" data-version="4" data-print="{PRINT}">"#));
    hasnt(&main, "data-lib=\"skip\"");
    // 고친 글: 달라진 곳과 「이번에는 보내지 않기」. 보낸 뒤 글의 상태(공개)를 보고 리베레토에서 일어날 일을 말한다
    let main = w.main("/libretto/send/43");
    has(&main, "<h1>수정한 글 다시 보내기</h1>");
    has(&main, "공개한 글은 그대로예요");
    has(&main, r#"<del><span class="vh">빠진 글 </span>옛 줄</del><ins><span class="vh">들어간 글 </span>고친 줄</ins>"#);
    has(&main, r#"data-lib="skip" data-item="43" data-version="4">이번에는 보내지 않기</button>"#);
    has(&main, r#"data-resend="true">"#);
    let all = w.main("/libretto/send/43?all=1&did=lib_skipped");
    has(&all, r#"<a href="/libretto/send/43?all=1" class="on" aria-current="page">글 전체</a>"#);
    has(&all, "이번 수정은 보내지 않아요.");
    // 보낸 글: 멈춘 줄은 다시 보내기와 취소, 받은 줄은 열기와 달라진 곳
    let main = w.main("/libretto/sends/9");
    has(&main, r#"<span class="hpill stop">멈춤</span>"#);
    has(&main, r#"<button type="button" class="pri" data-lib="again" data-id="9">다시 보내기</button>"#);
    has(&main, r#"<button type="button" data-lib="cancel" data-id="9">보내기 취소</button>"#);
    has(&main, "리베레토가 토큰을 받지 않았어요.");
    let main = w.main("/libretto/sends/7");
    has(&main, "<h1>보낸 글</h1>");
    has(&main, r#"<a href="/libretto/send/43">달라진 곳 보기</a>"#);
    hasnt(&main, "data-lib=");
    // 없는 줄, 틀린 주소, 모르는 알림 코드
    assert_eq!(w.get("/libretto/sends/77").0, 404);
    assert_eq!(w.get("/libretto/sends/abc").0, 404);
    assert_eq!(w.get("/libretto/other").0, 404);
    let odd = w.main("/libretto/sends/7?did=%3Cx%3E");
    hasnt(&odd, "&lt;x&gt;");
    hasnt(&odd, r#"class="said note""#);
}

#[test]
fn note_pages_hold_a_slot_for_the_libretto_box() {
    let w = Web::start(routes());
    let (code, body) = w.get("/item/42");
    assert_eq!(code, 200);
    // 곁 칸 끝(연결 카드 뒤)에 숨긴 자리. 채우는 스크립트를 싣는다
    has(&body, r#"<section class="card libside" id="libside" data-item="42" hidden></section></aside></form>"#);
    has(&body, r#"<script src="/a/libretto."#);
    let (code, side) = w.get("/libretto/side?item=42");
    assert_eq!(code, 200);
    let side: Value = serde_json::from_str(&side).unwrap();
    let html = side["html"].as_str().unwrap();
    has(html, r#"<section class="card libside" aria-label="리베레토"><h2>리베레토</h2>"#);
    has(html, r#"<a class="btn" href="/libretto/send/42">"#);
    assert_eq!(w.get("/libretto/side?item=x").0, 400);
    // 다른 화면에는 싣지 않는다
    hasnt(w.body("/tasks"), "/a/libretto.");
}

#[test]
fn libretto_act_goes_to_the_api_as_the_owner() {
    let o = owned(json!({}));
    let port = o.screen.port(true);
    let (code, got) = common::send(port, "POST", "/libretto/act", Some(br#"{"op": "switch", "on": false}"#), &EDIT);
    assert_eq!((code, got.clone()), (200, json!({"ok": true, "did": "lib_off"})), "{got}");
    // 확인한 뒤 글이 바뀌었으면 API 의 거절을 그대로 넘긴다
    let send = format!(r#"{{"op": "send", "item": 42, "version": 4, "print": "{PRINT}"}}"#);
    let (code, got) = common::send(port, "POST", "/libretto/act", Some(send.as_bytes()), &EDIT);
    assert_eq!(code, 409, "{got}");
    assert_eq!(got["error"], "send_changed");
    // 머리글이 없거나 칸이 틀리면 API 에 닿지 않는다
    let (code, _) =
        common::send(port, "POST", "/libretto/act", Some(br#"{"op": "switch", "on": false}"#), &[("Content-Type", "application/json")]);
    assert_eq!(code, 403);
    let (code, got) = common::send(port, "POST", "/libretto/act", Some(br#"{"op": "switch", "on": "yes"}"#), &EDIT);
    assert_eq!((code, got["error"].clone()), (400, json!("bad_request")), "{got}");
    let posts = o.posts.lock().unwrap().clone();
    assert_eq!(
        posts,
        vec![
            ("/libretto/switch".to_owned(), json!({"actor": "user", "on": false})),
            ("/libretto/send".to_owned(), json!({"actor": "user", "item": 42, "version": 4, "print": PRINT})),
        ]
    );
}

#[test]
fn libretto_off_in_the_config_leaves_no_trace() {
    let o = owned(json!({"modules": {"enabled": ["work"]}}));
    let port = o.screen.port(true);
    let get = |p: &str| o.get(p);
    assert_eq!(get("/libretto").0, 404);
    assert_eq!(get("/libretto/side?item=42").0, 404);
    let (code, note) = get("/item/42");
    assert_eq!(code, 200);
    hasnt(&note, "libside");
    hasnt(&note, "/a/libretto.");
    hasnt(&note, r#"href="/libretto""#);
    let (code, _) = common::send(port, "POST", "/libretto/act", Some(br#"{"op": "switch", "on": false}"#), &EDIT);
    assert_eq!(code, 404);
}
