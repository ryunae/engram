//! 리베레토 연결(모듈 libretto)의 화면: 리베레토 화면([`libretto_home`], `/libretto`), 보낼 글 확인([`libretto_check`],
//! `/libretto/send/<노트>`), 보낸 글 하나([`libretto_sent`], `/libretto/sends/<줄>`), 노트 곁 칸의 리베레토 칸([`libretto_side_card`]).
//! 새 화면(engram-web `views/libretto.rs`)에서 옮겼다(2026-12-29). 동작 단추(`button[data-lib]`)는 libretto.js 가
//! `/libretto/act` 로 보내고(`edits/libretto.rs`), 끝나면 그 답의 화면을 `?did=<코드>` 로 연다([`LIB_DID`]).
//! 받은 글자(제목, 본문, 주소, 까닭)는 글자로만 그린다. 주소는 https 만 링크로 만든다. 배지는 손볼 때만 단다.

use super::*;

/// 원고 글은 원고 모듈이 묶어 내보내니 보내지 않는다(API 도 막는다). 노트 곁 칸도 없다.
pub const LIB_MANUSCRIPT_TYPE: &str = "원고 글";
/// 리베레토 화면의 구역 하나에 보이는 줄 수. 나머지는 수만 적는다.
pub const LIB_LIST: usize = 50;
/// 동작 뒤 주소(`?did=`)로 받는 알림 코드. 이 밖의 값은 보이지 않는다.
pub const LIB_DID: [&str; 11] = [
    "lib_sent",
    "lib_resent",
    "lib_held",
    "lib_skipped",
    "lib_sending",
    "lib_retry",
    "lib_stopped",
    "lib_cancelled",
    "lib_on",
    "lib_off",
    "lib_same",
];
/// 보내기 전 확인에서 막는 까닭(API `blocks`). 이 밖의 코드는 받지 않는다.
const BLOCKS: [&str; 10] = [
    "link_not_note",
    "link_sensitive",
    "link_secret",
    "link_no_title",
    "link_empty",
    "link_too_long",
    "link_off",
    "link_not_ready",
    "send_open",
    "already_sent",
];
/// 끝나지 않은 보내기 가운데 사람이 손볼 수 있는 것(다시 보내기, 취소).
const FIXABLE: [&str; 3] = ["retry", "off", "stopped"];
const OPEN: [&str; 4] = ["sending", "retry", "off", "stopped"];
const ORIGIN: &str = "글의 원본은 리베레토";
const EDITED: &str = "보낸 뒤 고침";
const HELD: &str = "곁에 둔 새 글이 있음";

// ---- 받은 값 읽기. 모양이 틀린 값은 없는 것으로 본다(화면이 끊기지 않게) ----

fn val<'a>(v: &'a Value, k: &str) -> &'a Value {
    match v {
        Value::Dict(m) => m.get(k).unwrap_or(&Value::Null),
        _ => &Value::Null,
    }
}

fn txt<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match val(v, k) {
        Value::Str(s) => Some(s),
        _ => None,
    }
}

fn int(v: &Value, k: &str) -> Option<String> {
    match val(v, k) {
        Value::Int(n) => Some(n.clone()),
        _ => None,
    }
}

fn yes(v: &Value, k: &str) -> bool {
    matches!(val(v, k), Value::Bool(true))
}

fn count(v: &Value, k: &str) -> usize {
    int(v, k).and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn list(v: &Value) -> &[Value] {
    match v {
        Value::List(l) => l,
        _ => &[],
    }
}

fn strs(v: &Value, k: &str) -> Vec<String> {
    list(val(v, k)).iter().filter_map(|x| if let Value::Str(t) = x { Some(t.clone()) } else { None }).collect()
}

fn there(v: &Value) -> Option<&Value> {
    (!matches!(v, Value::Null)).then_some(v)
}

/// 받는 쪽이 준 글 주소. API 가 등록한 https 사이트 안의 것만 남기지만 여기서도 https 만 링크로 만든다.
fn away(url: Option<&str>) -> Option<String> {
    url.filter(|u| u.starts_with("https://") && u.len() <= 2000 && !u.chars().any(|c| c.is_whitespace() || c.is_control()))
        .map(str::to_owned)
}

/// 때. 오늘이면 시각, 아니면 월/일과 시각(보는 기기의 시간대).
fn when(v: Option<&str>, today: Date) -> Option<String> {
    let t = date::here_of(v?)?;
    Some(if t.date == today { t.hm() } else { format!("{} {}", md_day(t.date), t.hm()) })
}

/// 받는 쪽 날짜(`2026-12-26`)를 월/일로.
fn day_text(v: Option<&str>) -> Option<String> {
    Some(md_day(Date::of(v?).ok()?))
}

// ---- 말(옛 화면의 「~요」 말투) ----

/// 동작 뒤 알림. 둘째 값이 참이면 주의 색이다.
pub fn lib_did_text(code: &str) -> Option<(&'static str, bool)> {
    Some(match code {
        "lib_sent" => ("리베레토로 보냈어요. 초안으로 들어갔고 이제 글의 원본은 리베레토예요.", false),
        "lib_resent" => {
            ("고친 글을 리베레토로 보냈어요. 초안은 고친 글로 바뀌었고, 공개한 글은 리베레토에서 공개를 눌러야 바뀌어요.", false)
        }
        "lib_held" => {
            ("고친 글을 보냈어요. 리베레토에서도 고친 글이 있어 새 글을 곁에 뒀어요. 리베레토에서 열어 두 글을 견주어 골라 주세요.", false)
        }
        "lib_skipped" => ("이번 고침은 리베레토로 보내지 않아요. 노트를 또 고치면 다시 물어요.", false),
        "lib_sending" => ("보내는 중이에요. 리베레토의 답이 늦어 뒤에서 마저 보내요.", false),
        "lib_retry" => ("리베레토에 닿지 않아 다시 보낼 차례에 뒀어요. 켜져 있는 동안 저절로 다시 보내요.", true),
        "lib_stopped" => ("리베레토가 받지 않아 멈췄어요. 까닭을 보고 다시 보내거나 취소해 주세요.", true),
        "lib_cancelled" => ("보내기를 취소했어요. 앞서 보낸 것이 이미 도착했을 수 있어요.", false),
        "lib_on" => ("리베레토 연결을 켰어요. 저절로 나가는 글은 없어요.", false),
        "lib_off" => ("리베레토 연결을 껐어요. 기다리던 보내기도 멈췄어요.", false),
        "lib_same" => ("이미 그 상태라 그대로 뒀어요.", false),
        _ => return None,
    })
}

/// 막는 까닭의 글.
pub fn lib_block_text(code: &str) -> &'static str {
    match code {
        "link_off" => "리베레토 연결이 꺼져 있어요. 리베레토 화면에서 켠 뒤 보내요.",
        "link_not_ready" => "리베레토로 보낼 준비가 안 됐어요. 설정 파일 [libretto] 에 url 과 token_file 이 있어야 해요.",
        "link_sensitive" => "민감 태그가 있거나 숨긴 영역에 든 노트라 보내지 않아요.",
        "link_secret" => "비밀번호나 토큰처럼 보이는 글이 있어 보내지 않아요. 노트에서 지운 뒤 다시 확인해 주세요.",
        "link_not_note" => "노트만 보내요. 원고 글, 할 일, 일정은 보내지 않아요.",
        "link_no_title" => "제목이 없어 보내지 않아요. 노트에 제목을 적어 주세요.",
        "link_empty" => "본문이 없어 보내지 않아요.",
        "link_too_long" => "글이 너무 길어 보내지 않아요. 제목은 200자, 본문은 4만 자까지예요.",
        "send_open" => "이 노트의 보내기가 아직 끝나지 않았어요. 다시 보내거나 취소해 주세요.",
        "already_sent" => "지난번에 보낸 글과 제목, 본문이 같아 다시 보내지 않아요. 노트를 고치면 달라진 곳을 보고 다시 보낼 수 있어요.",
        _ => "보낼 수 없어요.",
    }
}

/// 보낸 줄의 상태 글.
pub fn lib_state(state: &str) -> &'static str {
    match state {
        "sending" => "보내는 중",
        "retry" => "다시 보낼 차례",
        "off" => "꺼져서 멈춤",
        "stopped" => "멈춤",
        "done" => "보냄",
        "cancelled" => "취소함",
        _ => "모름",
    }
}

/// 보낸 줄 하나의 상태 풀이.
fn state_note(state: &str) -> &'static str {
    match state {
        "sending" => "보내는 중이에요. 잠시 뒤 저절로 바뀌어요.",
        "retry" => {
            "리베레토에 잠깐 닿지 않아 다시 보낼 차례예요. 연결이 켜져 있는 동안 75시간까지 저절로 다시 보내요. 지금 다시 보내도 같은 글이 가요."
        }
        "off" => "연결을 끄거나 다시 켜서 멈췄어요. 다시 켜도 저절로 나가지 않으니 글을 확인하고 다시 보내기를 눌러 주세요.",
        "stopped" => "리베레토가 받지 않아 멈췄어요. 까닭을 고친 뒤 다시 보내거나 취소해 주세요.",
        "done" => "리베레토가 받았어요. 이제 글의 원본은 리베레토예요.",
        "cancelled" => "취소한 보내기예요. 노트에서 다시 보낼 수 있어요.",
        _ => "",
    }
}

/// 리베레토가 준 답(200)의 글.
fn answer_text(answer: &str) -> &'static str {
    match answer {
        "accepted" => "초안으로 받음",
        "held" => "리베레토에서 고친 글이 있어 새 글을 곁에 둠",
        "same" => "같은 글이 이미 있음",
        "old" => "더 새 글이 있어 받지 않음",
        _ => "받음",
    }
}

/// 보낸 줄이 멈춘 까닭. 모르는 코드는 코드를 함께 적는다(영문 소문자, 숫자, 밑줄만).
fn error_text(code: &str) -> String {
    match code {
        "bad_token" => "리베레토가 토큰을 받지 않았어요. 양쪽에 같은 토큰을 넣었는지 봐 주세요.".to_owned(),
        "connection_off" => "리베레토 쪽 연결이 꺼져 있어요. 토큰을 아직 넣지 않았거나 리베레토에서 껐어요.".to_owned(),
        "gave_up" => "75시간 동안 닿지 않아 멈췄어요.".to_owned(),
        "dns" | "unreachable" | "transport" => "리베레토에 닿지 않았어요.".to_owned(),
        "timeout" => "리베레토가 늦게 답해 기다리다 멈췄어요.".to_owned(),
        "redirect" => "리베레토가 다른 주소로 보내려 해 따라가지 않았어요. 설정 url 끝에 / 가 있는지 봐 주세요.".to_owned(),
        "store_down" => "리베레토의 저장소가 잠깐 멈췄어요.".to_owned(),
        "id_reused" => "같은 번호로 다른 글이 이미 갔어요. 취소한 뒤 노트에서 다시 보내 주세요.".to_owned(),
        "too_large" | "body_too_large" => "글이 너무 커서 받지 않았어요.".to_owned(),
        other => format!("리베레토가 받지 않았어요({}).", plain_code(other)),
    }
}

/// 손볼 글 줄의 짧은 까닭.
fn error_short(code: &str) -> &'static str {
    match code {
        "bad_token" => "토큰 거절",
        "connection_off" => "리베레토 쪽 꺼짐",
        "gave_up" => "75시간 지남",
        "dns" | "unreachable" | "transport" => "닿지 않음",
        "timeout" => "늦은 답",
        "redirect" => "주소 바뀜",
        "store_down" => "저장소 멈춤",
        "id_reused" => "번호 겹침",
        _ => "받지 않음",
    }
}

fn plain_code(code: &str) -> String {
    code.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_').take(64).collect()
}

/// 리베레토 글의 상태 글(posts.read.v1 의 state).
fn post_state(state: &str) -> &'static str {
    match state {
        "draft" => "초안",
        "going" => "올라가는 중",
        "published" => "공개",
        "editing" => "고치는 중",
        "dropped" => "버림",
        _ => "모름",
    }
}

/// 고친 글을 보내면 리베레토에서 일어나는 일. 그 글의 지금 상태마다 다르고, 모르면 어느 쪽에도 맞는 말이다.
fn resend_post(state: &str) -> &'static str {
    match state {
        "draft" => "리베레토의 초안이 고친 글로 바뀌어요. 리베레토에서 공개를 누르기 전에는 사이트에 나오지 않아요.",
        "going" | "published" | "editing" => {
            "공개한 글은 그대로 있어요. 리베레토에 고치는 글이 하나 생기고, 리베레토에서 공개를 눌러야 바뀌어요."
        }
        "dropped" => "리베레토에서 버린 글이에요. 보내면 초안으로 돌아와요. 리베레토에서 공개를 누르기 전에는 사이트에 나오지 않아요.",
        _ => "공개한 글은 그대로 있어요. 아직 초안이면 초안이 고친 글로 바뀌어요. 어느 쪽이든 리베레토에서 공개를 눌러야 사이트에 나와요.",
    }
}

/// 공개 전에 채울 칸. 다섯 개까지 적고 나머지는 수만.
fn blanks_text(names: &[String]) -> String {
    let shown: Vec<&str> = names.iter().map(String::as_str).take(5).collect();
    match names.len().saturating_sub(shown.len()) {
        0 => format!("{} 남음", shown.join(", ")),
        more => format!("{} 외 {more}칸 남음", shown.join(", ")),
    }
}

/// 글 목록을 못 읽은 까닭(짧게).
fn posts_error(code: &str) -> String {
    match code {
        "connection_off" => "리베레토 쪽 연결이 꺼져 있어요".to_owned(),
        "bad_token" => "리베레토가 토큰을 받지 않았어요".to_owned(),
        "store_down" => "리베레토의 저장소가 잠깐 멈췄어요".to_owned(),
        "dns" | "unreachable" | "transport" | "crash" => "리베레토에 닿지 않았어요".to_owned(),
        "timeout" => "리베레토가 늦게 답했어요".to_owned(),
        "redirect" => "리베레토가 다른 주소로 보내려 해 따라가지 않았어요".to_owned(),
        "bad_json" | "bad_data" | "too_large" => "리베레토의 답이 약속한 모양과 달라요".to_owned(),
        c if c.starts_with("status_5") => "리베레토가 잠시 답하지 못했어요".to_owned(),
        other => match plain_code(other) {
            c if c.is_empty() => "리베레토가 글 목록을 주지 않았어요".to_owned(),
            c => format!("리베레토가 글 목록을 주지 않았어요({c})"),
        },
    }
}

// ---- 부품 ----

/// 알림 한 줄(`?did=`). 모르는 코드면 없다.
fn did_line(did: Option<&str>) -> String {
    match did.and_then(lib_did_text) {
        Some((text, warn)) => format!(r#"<p class="said{}" role="status">{}</p>"#, if warn { "" } else { " note" }, e(text)),
        None => String::new(),
    }
}

/// 주의 한 줄(막는 까닭, 못 읽음). 링크는 그 일을 고치는 곳이다.
fn warn_line(text: &str, link: Option<(&str, String)>) -> String {
    let a = link.map_or(String::new(), |(t, h)| format!(r#" <a href="{}">{}</a>"#, e(&h), e(t)));
    format!(r#"<p class="unread" role="status">{}{a}</p>"#, e(text))
}

fn note_line(text: &str) -> String {
    format!(r#"<p class="m">{}</p>"#, e(text))
}

fn field(k: &str, v: &str) -> String {
    format!(r#"<p><span class="m">{}</span> {}</p>"#, e(k), e(v))
}

/// 동작 단추. libretto.js 가 `data-lib` 동작과 `data-*` 칸을 `/libretto/act` 로 보낸다.
fn act(op: &str, attrs: &[(&str, &str)], label: &str, pri: bool) -> String {
    let more: String = attrs.iter().map(|(k, v)| format!(r#" data-{k}="{}""#, e(v))).collect();
    let cls = if pri { r#" class="pri""# } else { "" };
    let lead = if op == "send" { icon("send") } else { String::new() };
    format!(r#"<button type="button"{cls} data-lib="{op}"{more}>{lead}{}</button>"#, e(label))
}

/// 리베레토 주소로 가는 단추 모양 링크(같은 창, 주소를 넘기지 않는다).
fn open_link(url: &str) -> String {
    format!(r#"<a class="btn" href="{}" rel="noreferrer">{}리베레토에서 열기</a>"#, e(url), icon("external-link"))
}

/// 단추 줄(공용 `.btnrow`)과 그 아래 알림 자리(동작이 실패하면 libretto.js 가 까닭을 적는다).
fn acts_row(inner: &str) -> String {
    if inner.is_empty() {
        return String::new();
    }
    format!(r#"<div class="btnrow">{inner}</div>{SAID}"#)
}

/// 위치 줄: 리베레토 > (있으면) 그 노트.
fn crumb_of(note: Option<(&str, &str)>) -> String {
    let mut links = vec![r#"<a href="/libretto">리베레토</a>"#.to_owned()];
    if let Some((id, title)) = note {
        links.push(format!(r#"<a href="/item/{}">{}</a>"#, e(id), e(if title.trim().is_empty() { "제목 없음" } else { title })));
    }
    format!(r#"<div class="crumb" role="navigation" aria-label="위치">{}</div>"#, links.join(r#"<span class="m">&gt;</span>"#))
}

/// 나갈 글 그대로(제목과 본문 글자, 그리지 않는다).
fn body_card(head: &str, title: &str, body: &str) -> String {
    let rows = format!(r#"<p class="libt">{}</p><pre class="libbody">{}</pre>"#, e(title), e(body));
    card_opt("libout", head, "", &rows, Opt::default())
}

/// 리베레토 글 한 줄의 제목. 빈 제목은 「제목 없음」으로, 리베레토가 줄인 끝의 말줄임표는 키보드 글자 `...` 로.
fn post_title(p: &Value) -> String {
    let t = txt(p, "title").unwrap_or("").trim();
    if t.is_empty() { "제목 없음".to_owned() } else { t.replace('\u{2026}', "...") }
}

/// 글을 여는 주소. 공개한 글은 공개 주소, 그 밖은 어드민 주소가 먼저다. doc 으로 주소를 만들지 않는다.
fn post_link(p: &Value) -> Option<String> {
    let (page, admin) = (away(txt(p, "page")), away(txt(p, "admin")));
    match txt(p, "state") {
        Some("published" | "going") => page.or(admin),
        _ => admin.or(page),
    }
}

fn held(p: &Value) -> bool {
    yes(p, "held")
}

/// 공개한 날(보는 기기의 시간대).
fn published_day(p: &Value) -> Option<String> {
    Some(md_day(date::here_of(txt(p, "published")?)?.date))
}

/// 글 상태 뒤에 붙는 짧은 글(노트 칸): 곁에 둔 새 글, 남은 칸, 공개한 날, 읽음.
fn post_extra(p: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if held(p) {
        out.push(HELD.to_owned());
    }
    let blanks = strs(p, "blanks");
    if !blanks.is_empty() && matches!(txt(p, "state"), Some("draft" | "editing")) {
        out.push(blanks_text(&blanks));
    }
    if let Some(d) = published_day(p).filter(|_| matches!(txt(p, "state"), Some("published" | "editing"))) {
        out.push(format!("{d} 공개"));
    }
    if let Some(n) = int(p, "opens") {
        out.push(format!("{n}번 읽음"));
    }
    out
}

/// `GET /libretto/posts` 의 글 목록.
fn posts_of(v: &Value) -> &[Value] {
    list(val(val(v, "answer"), "posts"))
}

/// 받은 뒤 고친 노트(`GET /libretto/resends`) 가운데 나갈 글이 정말 달라진 것.
fn changed_of(v: &Value) -> Vec<&Value> {
    list(v).iter().filter(|r| yes(r, "changed")).collect()
}

/// 지운 판 칩(손볼 때만). 색은 공용 `.state`.
fn chip(word: &str, lv: &str) -> String {
    format!(r#"<span class="state{}">{}</span>"#, if lv.is_empty() { String::new() } else { format!(" {lv}") }, e(word))
}

// ---- 화면 ----

/// 주인 기기가 아닐 때.
pub fn libretto_not_mine() -> String {
    format!(r#"{}<section class="card"><p class="m">리베레토 연결은 주인 기기에서만 열려요.</p></section>"#, page_head("리베레토", ""))
}

/// 소유자 토큰이 없거나 범위가 모자랄 때.
pub fn libretto_no_token() -> String {
    format!(
        r#"{}<section class="card"><p class="m">리베레토 연결을 읽으려면 소유자 토큰이 필요해요.</p><p class="sub">설정 <code>token_dir</code> 폴더에 <code>owner_actor</code> 이름의 토큰 파일(owner 범위)이 있어야 해요. 맥에서 <code>engram-token --list</code> 로 확인해 주세요.</p></section>"#,
        page_head("리베레토", "")
    )
}

/// 리베레토 화면이 읽은 것. 연결이 꺼졌으면 상태만 읽는다(`more` 가 None). 못 읽은 칸은 null 이다.
pub struct LibHome<'a> {
    pub state: &'a Value,
    pub open: &'a Value,
    pub sends: &'a Value,
    pub posts: &'a Value,
    pub resends: &'a Value,
}

/// 머리 칸: 연결 상태와 켜기·끄기 단추. 손볼 수(`fix`)는 꺼져 있으면 세지 않는다.
fn switch_card(st: &Value, posts: &Value, today: Date) -> String {
    let on = yes(st, "on");
    let mut rows = vec![field("연결", if on { "켜짐" } else { "꺼짐" })];
    rows.push(field("보내는 곳", txt(st, "site").unwrap_or("설정에 없음")));
    if !yes(st, "token") {
        rows.push(field("토큰", "없음"));
    }
    rows.push(field("마지막 보냄", &when(txt(st, "last_done"), today).unwrap_or_else(|| "아직 없음".to_owned())));
    if on {
        let at = when(txt(posts, "read_at"), today);
        let n = posts_of(posts).len();
        rows.push(field("글 목록", &at.map_or_else(|| "아직 받지 못함".to_owned(), |at| format!("{n}편 | {at}에 받음"))));
    }
    let note = if !on {
        note_line("켜도 저절로 나가는 글은 없어요. 노트에서 확인하고 누른 글만 초안으로 가요.")
    } else if !yes(st, "ready") {
        let miss = match (txt(st, "site").is_some(), yes(st, "token")) {
            (false, false) => "받는 주소와 토큰 파일이 없어요",
            (false, true) => "받는 주소가 없거나 맞지 않아요",
            _ => "토큰 파일이 없거나 읽지 못했어요",
        };
        warn_line(
            &format!("켰지만 아직 보낼 수 없어요. {miss}. 설정 파일 [libretto] 에 url 과 token_file 을 적고 API 를 다시 켜 주세요."),
            None,
        )
    } else {
        String::new()
    };
    let button = if on {
        act("switch", &[("on", "false")], "연결 끄기", false)
    } else {
        act("switch", &[("on", "true")], "연결 켜기", true)
    };
    card_opt("libhead", "", "", &format!("{}{note}{}", kv_wide(&rows), acts_row(&button)), Opt { bare: true, ..Opt::default() })
}

/// 글 목록을 읽은 상태(읽는 중, 아직 못 받음, 못 읽음). 다 읽었으면 없다.
fn posts_note(v: &Value, today: Date) -> String {
    if matches!(v, Value::Null) {
        return unread("리베레토 글 목록을 읽지 못했어요.");
    }
    let read_at = when(txt(v, "read_at"), today);
    let reading = yes(v, "reading");
    if let Some(err) = txt(v, "error").filter(|e| !e.is_empty() && !reading) {
        let why = posts_error(err);
        return warn_line(
            &match read_at {
                Some(at) => format!("{why}. 아래는 {at}에 받은 목록이에요."),
                None => format!("{why}. 아직 글 목록을 받지 못했어요."),
            },
            None,
        );
    }
    match (read_at, reading) {
        (Some(_), _) => String::new(),
        (None, true) => note_line("리베레토에서 글 목록을 읽는 중이에요."),
        (None, false) => note_line("아직 리베레토에서 글 목록을 받지 못했어요."),
    }
}

/// 리베레토 화면. 머리 칸(연결과 단추), 그리고 켜져 있으면 손볼 글, 나온 글, 버린 글(있을 때만), 목록에 아직 없는 보낸 글.
pub fn libretto_home(h: &LibHome<'_>, did: Option<&str>, today: Date) -> R<String> {
    let st = h.state;
    let on = yes(st, "on");
    let pill_html = if !on {
        pill("m", "꺼짐")
    } else if !yes(st, "ready") {
        pill("warn", "준비 안 됨")
    } else {
        String::new()
    };
    // 카드는 옛 화면 목록 화면과 같은 한 칸(`.sheet`, 넓은 화면에서도 읽는 폭)에 쌓는다
    let mut out =
        page_head_with("리베레토", &pill_html) + &did_line(did) + r#"<div class="sheet read">"# + &switch_card(st, h.posts, today);
    if !on {
        return Ok(out + "</div>");
    }
    let posts = posts_of(h.posts);
    let again = changed_of(h.resends);
    out += &posts_note(h.posts, today);

    // 손볼 글: 멈춘 보내기(보내는 중도), 고친 노트, 리베레토에서 할 글(곁에 둔 새 글이 먼저, 그다음 초안과 고치는 중)
    let mut fix: Vec<LRow> = Vec::new();
    for r in list(h.open) {
        let Some(sid) = int(r, "id") else { continue };
        let state = txt(r, "state").unwrap_or("");
        let mut meta = Vec::new();
        if let Some(err) = txt(r, "error").filter(|e| !e.is_empty()) {
            meta.push(error_short(err).to_owned());
        }
        meta.extend(when(txt(r, "tried_at"), today));
        fix.push(LRow {
            key: format!("lib:send:{sid}"),
            href: Some(format!("/libretto/sends/{sid}")),
            title: txt(r, "title").unwrap_or("").to_owned(),
            chip: chip(lib_state(state), if state == "sending" { "" } else { "blocked" }),
            meta,
            dim: false,
        });
    }
    for r in &again {
        let Some(item) = int(r, "item_id") else { continue };
        let mut meta = Vec::new();
        if let Some(p) = txt(r, "doc").and_then(|d| posts.iter().find(|p| txt(p, "doc") == Some(d))) {
            meta.push(post_state(txt(p, "state").unwrap_or("")).to_owned());
            let blanks = strs(p, "blanks");
            if held(p) {
                meta.push(HELD.to_owned());
            } else if !blanks.is_empty() {
                meta.push(blanks_text(&blanks));
            }
        }
        meta.extend(when(txt(r, "edited_at"), today).map(|t| format!("{t} 고침")));
        fix.push(LRow {
            key: format!("lib:note:{item}"),
            href: Some(format!("/libretto/send/{item}")),
            title: txt(r, "title").unwrap_or("").to_owned(),
            chip: chip(EDITED, "decision"),
            meta,
            dim: false,
        });
    }
    let newest = |k: &'static str| move |a: &&Value, b: &&Value| txt(b, k).cmp(&txt(a, k)).then_with(|| post_title(a).cmp(&post_title(b)));
    let mut todo: Vec<&Value> = posts
        .iter()
        .filter(|p| held(p) || matches!(txt(p, "state"), Some("draft" | "editing")))
        .filter(|p| txt(p, "doc").is_none_or(|d| !again.iter().any(|r| txt(r, "doc") == Some(d))))
        .collect();
    todo.sort_by(|a, b| held(b).cmp(&held(a)).then_with(|| newest("edited")(a, b)));
    for p in todo {
        let mut meta = vec![post_state(txt(p, "state").unwrap_or("")).to_owned()];
        let blanks = strs(p, "blanks");
        if !held(p) && !blanks.is_empty() {
            meta.push(blanks_text(&blanks));
        }
        meta.push(if held(p) { "리베레토에서 고르기" } else { "리베레토에서 마무리" }.to_owned());
        meta.extend(when(txt(p, "edited"), today).map(|t| format!("{t} 고침")));
        fix.push(LRow {
            key: format!("lib:post:{}", txt(p, "doc").map_or_else(|| post_title(p), str::to_owned)),
            href: post_link(p),
            title: post_title(p),
            chip: if held(p) { chip("고를 글 있음", "decision") } else { String::new() },
            meta,
            dim: false,
        });
    }
    out += &section("libfix", "손볼 글", &fix, "손볼 글이 없어요", "", matches!(h.open, Value::Null));

    if there(val(h.posts, "answer")).is_some() {
        // 나온 글: 올라가는 중이 먼저, 그다음 공개한 때가 새것부터
        let mut shown: Vec<&Value> = posts.iter().filter(|p| matches!(txt(p, "state"), Some("going" | "published" | "editing"))).collect();
        shown.sort_by(|a, b| {
            (txt(b, "state") == Some("going")).cmp(&(txt(a, "state") == Some("going"))).then_with(|| newest("published")(a, b))
        });
        let rows: Vec<LRow> = shown.iter().map(|p| out_row(p)).collect();
        let a = val(h.posts, "answer");
        let tally = match (day_text(txt(a, "from")), day_text(txt(a, "to"))) {
            (Some(f), Some(t)) if f == t => format!("읽음은 {t} 하루"),
            (Some(f), Some(t)) => format!("읽음은 {f}부터 {t}까지"),
            _ => String::new(),
        };
        out += &section("libposts", "나온 글", &rows, "아직 공개한 글이 없어요", &tally, false);
        let mut dropped: Vec<&Value> = posts.iter().filter(|p| txt(p, "state") == Some("dropped")).collect();
        dropped.sort_by(newest("edited"));
        if !dropped.is_empty() {
            let rows: Vec<LRow> = dropped.iter().map(|p| dropped_row(p, today)).collect();
            out += &section("libdropped", "버린 글", &rows, "", "", false);
        }
    }

    // 보낸 글: 글 목록을 받았으면 목록에 아직 없는 것만(목록에 있는 글은 위 구역에 있다)
    let known: Vec<&str> = posts.iter().filter_map(|p| txt(p, "doc")).collect();
    let listed = there(val(h.posts, "answer")).is_some();
    let sent: Vec<LRow> = list(h.sends)
        .iter()
        .filter(|r| txt(r, "state") == Some("done") && !txt(r, "doc").is_some_and(|d| known.contains(&d)))
        .filter_map(|r| {
            let sid = int(r, "id")?;
            let mut meta: Vec<String> = when(txt(r, "done_at"), today).into_iter().collect();
            if let Some(a) = txt(r, "answer") {
                meta.push(answer_text(a).to_owned());
            }
            let edited = int(r, "item_id").is_some_and(|i| again.iter().any(|a| int(a, "item_id").as_deref() == Some(i.as_str())));
            Some(LRow {
                key: format!("lib:sent:{sid}"),
                href: Some(away(txt(r, "url")).unwrap_or_else(|| format!("/libretto/sends/{sid}"))),
                title: txt(r, "title").unwrap_or("").to_owned(),
                chip: if edited { chip(EDITED, "decision") } else { String::new() },
                meta,
                dim: false,
            })
        })
        .collect();
    if !listed || !sent.is_empty() || matches!(h.sends, Value::Null) {
        out += &section("libsent", "보낸 글", &sent, "아직 보낸 글이 없어요", "", matches!(h.sends, Value::Null));
    }
    Ok(out + "</div>")
}

/// 구역 카드 하나. 줄이 [`LIB_LIST`] 넘게면 나머지는 수만 적는다. `failed` 면 줄 대신 못 읽었다는 알림이다.
fn section(kind: &str, title: &str, rows: &[LRow], empty: &str, tally: &str, failed: bool) -> String {
    let body = if failed {
        unread(&format!("{title}을 읽지 못했어요."))
    } else if rows.is_empty() {
        note_line(empty)
    } else {
        let more = rows.len().saturating_sub(LIB_LIST);
        let tail = if more > 0 { note_line(&format!("그 밖 {more}개")) } else { String::new() };
        lrows(&rows[..rows.len().min(LIB_LIST)]) + &tail
    };
    // 구역 옆 한 줄(예: 읽음을 센 기간)은 줄 위의 흐린 글이다
    let body = if tally.is_empty() || failed || rows.is_empty() { body } else { note_line(tally) + &body };
    let n = if failed { String::new() } else { rows.len().to_string() };
    card_opt(kind, title, n, &body, Opt::default())
}

/// 나온 글 한 줄: 공개한 날(올라가는 중), 읽음, 어디서 썼는지, 고치는 중. 공개 주소가 먼저다.
fn out_row(p: &Value) -> LRow {
    let state = txt(p, "state").unwrap_or("");
    let mut meta = vec![match (state, published_day(p)) {
        ("going", _) | (_, None) => post_state(state).to_owned(),
        (_, Some(d)) => format!("{d} 공개"),
    }];
    if let Some(n) = int(p, "opens") {
        meta.push(format!("{n}번 읽음"));
    }
    meta.push(if txt(p, "doc").is_some() { "노트에서 보냄" } else { "리베레토에서 씀" }.to_owned());
    LRow {
        key: format!("lib:post:{}", txt(p, "doc").map_or_else(|| post_title(p), str::to_owned)),
        href: away(txt(p, "page")).or_else(|| post_link(p)),
        title: post_title(p),
        chip: if state == "editing" { chip("고치는 중", "") } else { String::new() },
        meta,
        dim: false,
    }
}

fn dropped_row(p: &Value, today: Date) -> LRow {
    let mut meta = vec![when(txt(p, "edited"), today).map_or_else(|| "버림".to_owned(), |t| format!("{t} 버림"))];
    meta.push(if txt(p, "doc").is_some() { "노트에서 보냄" } else { "리베레토에서 씀" }.to_owned());
    LRow {
        key: format!("lib:post:{}", txt(p, "doc").map_or_else(|| post_title(p), str::to_owned)),
        href: post_link(p),
        title: post_title(p),
        chip: String::new(),
        meta,
        dim: true,
    }
}

/// 보낼 글 확인에 쓰는 것. `posts` 는 그 노트의 리베레토 글 목록(못 읽었으면 null)이다.
pub struct LibCheck<'a> {
    pub id: &'a str,
    pub preview: &'a Value,
    pub posts: &'a Value,
    /// 글 전체를 보는가(`?all=1`). 고친 글에서만 뜻이 있다.
    pub all: bool,
}

/// `(화면 이름, 본문)`. 받은 적 있는 노트를 고쳤으면 「고친 글 다시 보내기」다: 지난번에 보낸 글과 달라진 곳, 리베레토에서
/// 일어날 일, 「고친 글 보내기」와 「이번에는 안 보냄」.
pub fn libretto_check(c: &LibCheck<'_>, did: Option<&str>, today: Date) -> R<(String, String)> {
    let v = c.preview;
    let item = val(v, "item");
    let note_title = txt(item, "title").unwrap_or("");
    let version = int(item, "version").unwrap_or_default();
    let blocks: Vec<&'static str> = strs(v, "blocks").iter().filter_map(|x| BLOCKS.iter().find(|b| *b == x).copied()).collect();
    let open = there(val(v, "open"));
    let last = there(val(v, "last"));
    // 받은 적 있고 지난번 글과 다르면 고친 글 다시 보내기(리베레토에서 버린 글이면 같은 글도 다시 간다)
    let resend = last.is_some() && !yes(v, "same");
    let skipped = resend && yes(v, "skipped");
    let head = if resend { "고친 글 다시 보내기" } else { "보낼 글 확인" };

    let mut out = crumb_of(Some((c.id, note_title))) + &page_head(head, "") + &did_line(did) + r#"<div class="sheet read">"#;
    // 막는 까닭과 안내 줄은 한 덩어리(카드 사이 간격이 줄마다 벌어지지 않게)
    let mut intro = String::new();
    for code in &blocks {
        let link = match *code {
            "link_off" => Some(("리베레토 화면", "/libretto".to_owned())),
            "send_open" => open.and_then(|o| int(o, "id")).map(|sid| ("보내기 보기", format!("/libretto/sends/{sid}"))),
            _ => None,
        };
        intro += &warn_line(lib_block_text(code), link);
    }
    if resend {
        let state = posts_of(c.posts).first().and_then(|p| txt(p, "state")).unwrap_or("");
        intro += &note_line(resend_post(state));
        intro +=
            &note_line("리베레토에서 고친 것은 덮지 않아요. 그사이 리베레토에서도 고쳤다면 두 글을 나란히 두고 리베레토에서 고르게 해요.");
        if skipped {
            intro += &note_line("이번 고침은 안 보내기로 했어요. 노트를 또 고치면 다시 물어요. 지금 보내도 돼요.");
        }
    } else {
        intro += &note_line(
            "보내면 리베레토에 초안으로 들어가고, 그 뒤 글의 원본은 리베레토예요. 노트를 고쳐도 리베레토 글은 저절로 바뀌지 않아요.",
        );
    }
    out += &format!("<div>{intro}</div>");
    let (title, body) = (txt(v, "title").unwrap_or(""), txt(v, "body").unwrap_or(""));
    match there(val(v, "diff")).filter(|_| resend) {
        Some(d) => out += &diff_card(c.id, d, title, body, c.all),
        None => out += &body_card("나갈 글", title, body),
    }

    // 칸 줄은 단추 바로 위다(무엇이 어디로 얼마나 나가는지 보고 누른다)
    let mut rows = vec![field("보내는 곳", txt(v, "site").unwrap_or("설정에 없음")), field("글자 수", &format!("{}자", count(v, "chars")))];
    let people = strs(v, "people");
    if !people.is_empty() {
        rows.push(field("사람", &people.join(", ")));
    }
    let images: Vec<String> =
        strs(v, "images").into_iter().map(|a| if a.trim().is_empty() { "이름 없는 그림".to_owned() } else { a }).collect();
    if !images.is_empty() {
        rows.push(field("빠진 그림", &format!("{}개 | {}", images.len(), images.join(", "))));
    }
    let links = strs(v, "links");
    if !links.is_empty() {
        rows.push(field("푼 링크", &format!("{}개 | {}", links.len(), links.join(", "))));
    }
    for (k, n) in [("가린 링크", count(v, "hidden")), ("안쪽 주소", count(v, "inner"))] {
        if n > 0 {
            rows.push(field(k, &format!("{n}개")));
        }
    }
    let lowered = count(v, "lowered");
    if lowered > 0 {
        rows.push(field("내린 소제목", &format!("{lowered}개. 리베레토는 소제목을 ## 부터 받아 한 단계씩 내렸어요")));
    }
    let marks = count(v, "marks");
    if marks > 0 {
        rows.push(field("확인 표시", &format!("{marks}곳. 리베레토에서 고치기 전에는 공개되지 않아요")));
    }
    if let Some(l) = last {
        rows.push(field("받은 때", &when(txt(l, "done_at"), today).unwrap_or_default()));
    }
    // 칸 줄과 단추는 한 카드에 둔다(무엇이 어디로 나가는지 바로 위에서 보고 누른다)
    out += r#"<section class="card libgo">"#;
    out += &kv_wide(&rows);

    let mut acts = String::new();
    if blocks.is_empty() {
        let print = txt(v, "print").unwrap_or("");
        let mut attrs = vec![("item", c.id), ("version", version.as_str()), ("print", print)];
        if resend {
            attrs.push(("resend", "true"));
        }
        acts += &act("send", &attrs, if resend { "고친 글 보내기" } else { "리베레토로 보내기" }, true);
    }
    // 이번에는 안 보냄: 막는 까닭이 있어도(예: 민감 태그를 붙임) 묻지 않게 할 수 있다. 이미 안 보내기로 한 판이면 없다
    if resend && !skipped {
        acts += &act("skip", &[("item", c.id), ("version", version.as_str())], "이번에는 안 보냄", false);
    }
    if let Some(u) = last.and_then(|l| away(txt(l, "url"))) {
        acts += &open_link(&u);
    }
    if resend && !skipped && !acts.is_empty() {
        out += &note_line("안 보내면 노트를 또 고칠 때까지 묻지 않아요.");
    }
    out += &acts_row(&acts);
    Ok((head.to_owned(), out + "</section></div>"))
}

/// 고친 글의 달라진 곳 카드. 칩 둘(달라진 곳, 글 전체)로 바꿔 본다. 늘 지난번에 보낸 글과 견준 것이다.
fn diff_card(id: &str, d: &Value, title: &str, body: &str, all: bool) -> String {
    let t = there(val(d, "title")).map(|t| (txt(t, "before").unwrap_or(""), txt(t, "after").unwrap_or("")));
    let n = count(d, "count");
    let note = match (n, t.is_some()) {
        (0, true) => "지난번에 보낸 글과 견줌, 제목만".to_owned(),
        (n, true) => format!("지난번에 보낸 글과 견줌, 제목과 {n}곳"),
        (n, false) => format!("지난번에 보낸 글과 견줌, {n}곳"),
    };
    let here = format!("/libretto/send/{id}");
    let seg_a = |href: String, word: &str, on: bool| {
        format!(r#"<a href="{}"{}>{}</a>"#, e(&href), if on { r#" class="on" aria-current="page""# } else { "" }, e(word))
    };
    let seg = format!(
        r#"<div class="seg kinds" role="group" aria-label="보기">{}{}</div>"#,
        seg_a(here.clone(), "달라진 곳", !all),
        seg_a(format!("{here}?all=1"), "글 전체", all)
    );
    let inner = if all {
        format!(r#"<p class="libt">{}</p><pre class="libbody">{}</pre>"#, e(title), e(body))
    } else {
        weave(t, list(val(d, "pieces")), count(d, "more"))
    };
    card_opt("libdiff", "달라진 곳", "", &(note_line(&note) + &seg + &inner), Opt::default())
}

/// 보낸 글 하나에 쓰는 것. `resends` 는 그 노트의 고친 노트 목록(받은 줄일 때만 읽고, 아니면 null)이다.
pub struct LibSent<'a> {
    pub id: &'a str,
    pub row: &'a Value,
    pub resends: &'a Value,
}

/// `(화면 이름, 본문)`. 그 줄이 보낼 글 그대로, 상태와 까닭, 「다시 보내기」와 「보내기 취소」.
pub fn libretto_sent(s: &LibSent<'_>, did: Option<&str>, today: Date) -> R<(String, String)> {
    let row = s.row;
    let state = txt(row, "state").unwrap_or("");
    let fixable = FIXABLE.contains(&state);
    let item = int(row, "item_id");
    let note_title = txt(val(row, "item_now"), "title").or(txt(row, "title")).unwrap_or("").to_owned();
    let head = if fixable || state == "sending" { "보낼 글 확인" } else { "보낸 글" };
    let pill_html = match state {
        "off" | "stopped" => pill("stop", lib_state(state)),
        "retry" => pill("warn", lib_state(state)),
        "sending" | "cancelled" => pill("m", lib_state(state)),
        _ => String::new(),
    };
    let mut out = crumb_of(item.as_deref().map(|i| (i, note_title.as_str())))
        + &page_head_with(head, &pill_html)
        + &did_line(did)
        + r#"<div class="sheet read">"#;
    let mut intro = note_line(state_note(state));
    // 마지막으로 받은 줄이고 그 뒤 나갈 글이 달라졌으면 고친 글 다시 보내기로 가는 길
    if state == "done"
        && let Some(item) = &item
        && changed_of(s.resends).iter().any(|r| int(r, "send").as_deref() == Some(s.id))
    {
        intro += &format!(
            r#"<p class="m">보낸 뒤 노트를 고쳤어요. 리베레토 글은 그대로예요. <a href="/libretto/send/{}">달라진 곳 보기</a></p>"#,
            e(item)
        );
    }
    out += &format!("<div>{intro}</div>");
    out += &body_card(if state == "done" { "보낸 글" } else { "나갈 글" }, txt(row, "title").unwrap_or(""), txt(row, "body").unwrap_or(""));

    let mut rows = vec![field("상태", lib_state(state))];
    if state != "done" && state != "cancelled" {
        rows.push(field("시도", &format!("{}번", count(row, "tries"))));
    }
    if let Some(t) = when(txt(row, "tried_at"), today) {
        rows.push(field("마지막 시도", &t));
    }
    if state == "retry"
        && let Some(t) = when(txt(row, "next_at"), today)
    {
        rows.push(field("다음 시도", &t));
    }
    if let Some(err) = txt(row, "error").filter(|e| !e.is_empty()) {
        let mut why = error_text(err);
        if let Some(st) = int(row, "status").filter(|n| n != "0") {
            why.push_str(&format!(" | HTTP {st}"));
        }
        if let Some(dt) = txt(row, "detail").filter(|d| !d.trim().is_empty()) {
            why.push_str(&format!(" | {dt}"));
        }
        rows.push(field("까닭", &why));
    }
    if let Some(a) = txt(row, "answer") {
        rows.push(field("받은 답", answer_text(a)));
    }
    if state == "done"
        && let Some(t) = when(txt(row, "done_at"), today)
    {
        rows.push(field("받은 때", &t));
    }
    rows.push(field("글자 수", &format!("{}자", txt(row, "body").map_or(0, |b| b.chars().count()))));
    out += r#"<section class="card libgo">"#;
    out += &kv_wide(&rows);

    let mut acts = String::new();
    if fixable {
        acts += &act("again", &[("id", s.id)], "다시 보내기", true);
        acts += &act("cancel", &[("id", s.id)], "보내기 취소", false);
    }
    if let Some(u) = away(txt(row, "url")).filter(|_| state == "done") {
        acts += &open_link(&u);
    }
    if fixable {
        out += &note_line("취소해도 앞서 보낸 것이 이미 도착했을 수 있어요.");
    }
    out += &acts_row(&acts);
    Ok((head.to_owned(), out + "</section></div>"))
}

/// 노트 곁 칸의 리베레토 칸이 읽은 것. `posts` 는 그 노트의 리베레토 글 목록(못 읽었으면 null)이다.
pub struct LibSide<'a> {
    pub id: &'a str,
    pub state: &'a Value,
    pub sends: &'a Value,
    pub resends: &'a Value,
    pub posts: &'a Value,
}

/// 노트 곁 칸의 리베레토 칸. 연결이 꺼졌으면 없다. 보낸 적 없으면 「리베레토로 보내기」(보낼 글 확인으로), 끝나지 않은 보내기가
/// 있으면 그 상태와 「보낼 글 확인」, 받았으면 리베레토 글의 상태와 「리베레토에서 열기」, 받은 뒤 고쳤으면 「달라진 곳 보기」.
pub fn libretto_side_card(s: &LibSide<'_>, today: Date) -> String {
    if !yes(s.state, "on") {
        return String::new();
    }
    let rows = list(s.sends);
    let open = rows.iter().find(|r| OPEN.contains(&txt(r, "state").unwrap_or("")));
    let done = rows.iter().find(|r| txt(r, "state") == Some("done"));
    let post = posts_of(s.posts).first();
    let post_line = |p: &Value, extra: &[String]| {
        let mut parts = vec![format!("리베레토 {}", post_state(txt(p, "state").unwrap_or("")))];
        parts.extend(extra.iter().cloned());
        parts.push(ORIGIN.to_owned());
        parts.join(" | ")
    };
    let go = |href: String, label: &str, send: bool| {
        format!(r#"<a class="btn" href="{}">{}{}</a>"#, e(&href), if send { icon("send") } else { String::new() }, e(label))
    };
    let (line, warn, mut links) = match (open, done) {
        (Some(r), _) => {
            let state = txt(r, "state").unwrap_or("");
            let links = int(r, "id").map(|sid| go(format!("/libretto/sends/{sid}"), "보낼 글 확인", false)).unwrap_or_default();
            (Some(format!("보내기: {}", lib_state(state))), (state != "sending").then(|| lib_state(state)), links)
        }
        (None, Some(r)) => {
            let again = changed_of(s.resends).into_iter().find(|_| true);
            let edited = again.is_some();
            let line = match post {
                Some(p) => {
                    let mut extra = post_extra(p);
                    if edited {
                        extra.push(EDITED.to_owned());
                    }
                    post_line(p, &extra)
                }
                None => {
                    let mut parts = vec![format!("리베레토로 보냄 | {}", when(txt(r, "done_at"), today).unwrap_or_default())];
                    // 목록에 아직 없으면 받은 답으로: 곁에 둔 새 글이면 리베레토에서 골라야 한다
                    if txt(r, "answer") == Some("held") {
                        parts.push(HELD.to_owned());
                    }
                    if edited {
                        parts.push(EDITED.to_owned());
                    }
                    parts.push(ORIGIN.to_owned());
                    parts.join(" | ")
                }
            };
            let held_now = post.map_or(txt(r, "answer") == Some("held"), held);
            let warn = if again.is_some_and(|a| !yes(a, "skipped")) {
                Some(EDITED)
            } else if held_now {
                Some("고를 글 있음")
            } else {
                None
            };
            let links = if edited { go(format!("/libretto/send/{}", s.id), "달라진 곳 보기", false) } else { String::new() };
            // 곁에 둔 새 글이면 받은 답의 주소가 먼저다(리베레토 어드민의 두 글 견주어 고르기로 간다)
            let url = if txt(r, "answer") == Some("held") {
                away(txt(r, "url")).or_else(|| post.and_then(post_link))
            } else {
                post.and_then(post_link).or_else(|| away(txt(r, "url")))
            };
            return side_card(Some(line), warn, links + &url.map_or(String::new(), |u| open_link(&u)));
        }
        (None, None) => {
            (post.map(|p| post_line(p, &post_extra(p))), None, go(format!("/libretto/send/{}", s.id), "리베레토로 보내기", true))
        }
    };
    if let Some(u) = post.and_then(post_link) {
        links += &open_link(&u);
    }
    side_card(line, warn, links)
}

/// 노트 곁 칸 끝의 리베레토 칸 자리. 처음에는 숨겨 두고 libretto.js 가 `/libretto/side?item=` 의 칸으로 바꾼다(빈 글이면 그대로 숨김).
pub fn libretto_slot(id: &str) -> String {
    format!(r#"<section class="card libside" id="libside" data-item="{}" hidden></section>"#, e(id))
}

fn side_card(line: Option<String>, warn: Option<&str>, links: String) -> String {
    let head = match warn {
        Some(w) => format!("리베레토 {}", chip(w, "decision")),
        None => "리베레토".to_owned(),
    };
    let line = line.map_or(String::new(), |l| note_line(&l));
    let links = if links.is_empty() { String::new() } else { format!(r#"<div class="btnrow">{links}</div>"#) };
    format!(r#"<section class="card libside" aria-label="리베레토"><h2>{head}</h2>{line}{links}</section>"#)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engram_core::json;

    fn j(s: &str) -> Value {
        json::loads(s).unwrap()
    }

    const DAY: Date = Date { y: 2026, m: 12, d: 29 };

    #[test]
    fn only_https_answers_become_links() {
        assert_eq!(away(Some("https://example.com/p/1")).as_deref(), Some("https://example.com/p/1"));
        assert_eq!(away(Some("http://example.com/p/1")), None);
        assert_eq!(away(Some("javascript:alert(1)")), None);
        assert_eq!(away(Some("https://example.com/a b")), None);
        assert_eq!(away(None), None);
    }

    #[test]
    fn did_codes_have_words() {
        for c in LIB_DID {
            assert!(lib_did_text(c).is_some(), "{c}");
        }
        assert!(lib_did_text("nope").is_none());
        assert_eq!(did_line(Some("<x>")), "");
        assert!(did_line(Some("lib_stopped")).starts_with(r#"<p class="said" role="status">"#), "멈춤은 주의 색");
        assert!(did_line(Some("lib_sent")).starts_with(r#"<p class="said note" role="status">"#));
        for c in BLOCKS {
            assert_ne!(lib_block_text(c), lib_block_text("nope"), "{c}");
        }
    }

    /// 꺼진 연결은 머리 칸과 켜기 단추만, 켜진 연결은 손볼 글, 나온 글, 목록에 없는 보낸 글. 받은 글자는 글자로만.
    #[test]
    fn home_lists_what_needs_a_hand_first() {
        let off = j(r#"{"on": false, "site": null, "token": false, "ready": false, "last_done": null}"#);
        let null = Value::Null;
        let h = LibHome { state: &off, open: &null, sends: &null, posts: &null, resends: &null };
        let page = libretto_home(&h, None, DAY).unwrap();
        assert!(page.contains(r#"<span class="hpill m">꺼짐</span>"#), "{page}");
        assert!(page.contains(r#"data-lib="switch" data-on="true">연결 켜기</button>"#), "{page}");
        assert!(!page.contains("손볼 글"), "{page}");
        let on =
            j(r#"{"on": true, "site": "https://lib.example", "token": true, "ready": true, "last_done": "2026-12-28T05:00:00+00:00"}"#);
        let open =
            j(r#"[{"id": 9, "state": "stopped", "title": "<멈춘 글>", "error": "bad_token", "tried_at": "2026-12-29T01:00:00+00:00"}]"#);
        let sends = j(
            r#"[{"id": 9, "state": "stopped", "title": "멈춘 글"}, {"id": 7, "state": "done", "title": "목록 밖 글", "doc": "d7", "url": "https://lib.example/admin/d7", "answer": "accepted", "item_id": 70}, {"id": 5, "state": "done", "title": "나온 글", "doc": "d5"}]"#,
        );
        let posts = j(
            r#"{"read_at": "2026-12-29T01:30:00+00:00", "reading": false, "answer": {"from": "2026-12-22", "to": "2026-12-28", "posts": [{"doc": "d5", "state": "published", "title": "나온 글", "page": "https://lib.example/p/d5", "admin": "https://lib.example/admin/d5", "published": "2026-12-27T01:00:00+00:00", "opens": 12}, {"doc": null, "state": "draft", "title": "쓰는 글", "admin": "https://lib.example/admin/x", "blanks": ["요약"], "edited": "2026-12-28T01:00:00+00:00"}, {"doc": "d3", "state": "dropped", "title": "버린 글", "admin": "https://lib.example/admin/d3"}]}}"#,
        );
        let resends = j(r#"[{"item_id": 70, "send": 7, "title": "고친 노트", "doc": "d7", "changed": true}]"#);
        let h = LibHome { state: &on, open: &open, sends: &sends, posts: &posts, resends: &resends };
        let page = libretto_home(&h, Some("lib_on"), DAY).unwrap();
        assert!(!page.contains("hpill"), "정상이면 배지가 없다: {page}");
        assert!(page.contains(r#"data-lib="switch" data-on="false">연결 끄기</button>"#));
        assert!(page.contains("리베레토 연결을 켰어요"));
        let at = |s: &str| page.find(s).unwrap_or_else(|| panic!("{s} 없음: {page}"));
        assert!(at("손볼 글") < at("나온 글") && at("나온 글") < at("버린 글") && at("버린 글") < at("보낸 글 <span"), "{page}");
        assert!(page.contains(r#"<a class="lr" href="/libretto/sends/9" rel="noreferrer"><span class="lt">&lt;멈춘 글&gt; <span class="state blocked">멈춤</span></span><small>토큰 거절 | 10:00</small>"#), "{page}");
        assert!(page.contains(r#"href="/libretto/send/70""#) && page.contains(r#"<span class="state decision">보낸 뒤 고침</span>"#));
        assert!(page.contains(r#"href="https://lib.example/admin/x""#) && page.contains("요약 남음 | 리베레토에서 마무리"));
        assert!(page.contains(r#"href="https://lib.example/p/d5""#) && page.contains("12/27 공개 | 12번 읽음 | 노트에서 보냄"));
        assert!(page.contains(r#"<p class="m">읽음은 12/22부터 12/28까지</p><ul class="lrows">"#), "{page}");
        // 목록에 있는 글은 보낸 글에 다시 없다
        let sent = &page[at("보낸 글 <span")..];
        assert!(sent.contains("목록 밖 글") && !sent.contains(">나온 글<"), "{sent}");
        assert!(page.contains("글 목록</span> 3편 | 10:30에 받음"), "{page}");
    }

    #[test]
    fn check_shows_the_outgoing_text_and_its_button() {
        let print = "a".repeat(64);
        let preview = j(&format!(
            r#"{{"item": {{"id": 42, "version": 3, "title": "노트"}}, "title": "<제목>", "body": "본문 <b>", "chars": 6, "print": "{print}", "images": [""], "links": ["a"], "people": ["민수"], "hidden": 0, "inner": 1, "lowered": 0, "marks": 0, "blocks": [], "site": "https://lib.example", "open": null, "last": null, "same": false, "skipped": false, "diff": null}}"#
        ));
        let (head, page) = libretto_check(&LibCheck { id: "42", preview: &preview, posts: &Value::Null, all: false }, None, DAY).unwrap();
        assert_eq!(head, "보낼 글 확인");
        assert!(page.contains(r#"<a href="/item/42">노트</a>"#));
        assert!(page.contains(r#"<p class="libt">&lt;제목&gt;</p><pre class="libbody">본문 &lt;b&gt;</pre>"#), "{page}");
        assert!(page.contains("빠진 그림</span> 1개 | 이름 없는 그림") && page.contains("안쪽 주소</span> 1개"), "{page}");
        let button = format!(
            r##"<button type="button" class="pri" data-lib="send" data-item="42" data-version="3" data-print="{print}"><svg class="i" aria-hidden="true"><use href="#i-send"/></svg>리베레토로 보내기</button>"##
        );
        assert!(page.contains(&button), "{page}");
        assert!(page.find("글자 수") < page.find(r#"data-lib="send""#), "칸 줄은 단추 위");
        // 막는 까닭이 있으면 단추가 없다
        let blocked = j(
            r#"{"item": {"id": 42, "version": 3, "title": "노트"}, "title": "t", "body": "b", "blocks": ["link_off", "send_open"], "open": {"id": 9}, "last": null}"#,
        );
        let (_, page) = libretto_check(&LibCheck { id: "42", preview: &blocked, posts: &Value::Null, all: false }, None, DAY).unwrap();
        assert!(!page.contains("data-lib=") && page.contains(r#"<a href="/libretto/sends/9">보내기 보기</a>"#), "{page}");
    }

    #[test]
    fn resend_weaves_what_changed() {
        let preview = j(
            r#"{"item": {"id": 42, "version": 4, "title": "노트"}, "title": "새 제목", "body": "가\n나다", "print": "bbbb", "blocks": [], "last": {"id": 7, "url": "https://lib.example/admin/d7", "done_at": "2026-12-28T01:00:00+00:00"}, "same": false, "skipped": false, "diff": {"title": {"before": "옛 제목", "after": "새 제목"}, "pieces": [{"line": 2, "parts": [{"k": "cx", "t": "나"}, {"k": "del", "t": "라"}, {"k": "ins", "t": "다"}, {"k": "?", "t": "x"}]}], "count": 1, "more": 0}}"#,
        );
        let posts = j(r#"{"answer": {"posts": [{"doc": "d7", "state": "published"}]}}"#);
        let (head, page) = libretto_check(&LibCheck { id: "42", preview: &preview, posts: &posts, all: false }, None, DAY).unwrap();
        assert_eq!(head, "고친 글 다시 보내기");
        assert!(page.contains("공개한 글은 그대로 있어요"), "{page}");
        assert!(page.contains(r#"<p class="m">지난번에 보낸 글과 견줌, 제목과 1곳</p><div class="seg kinds""#), "{page}");
        assert!(page.contains(r#"<del><span class="vh">빠진 글 </span>라</del><ins><span class="vh">들어간 글 </span>다</ins>"#), "{page}");
        assert!(!page.contains(">x<"), "모르는 조각은 버린다");
        assert!(
            page.contains(r#"data-resend="true">"#) && page.contains(r#"data-lib="skip" data-item="42" data-version="4">이번에는 안 보냄"#)
        );
        assert!(page.contains(r#"href="https://lib.example/admin/d7""#));
        let (_, all) = libretto_check(&LibCheck { id: "42", preview: &preview, posts: &posts, all: true }, None, DAY).unwrap();
        assert!(all.contains(r#"<a href="/libretto/send/42?all=1" class="on" aria-current="page">글 전체</a>"#), "{all}");
        assert!(all.contains("<pre class=\"libbody\">가\n나다</pre>"));
    }

    #[test]
    fn sent_row_offers_again_and_cancel_only_when_stuck() {
        let row = j(
            r#"{"id": 9, "item_id": 42, "item_now": {"title": "지금 노트"}, "state": "stopped", "title": "t", "body": "b", "tries": 3, "error": "weird-code!", "status": 422, "detail": "nope"}"#,
        );
        let (head, page) = libretto_sent(&LibSent { id: "9", row: &row, resends: &Value::Null }, None, DAY).unwrap();
        assert_eq!(head, "보낼 글 확인");
        assert!(page.contains(r#"<span class="hpill stop">멈춤</span>"#), "{page}");
        assert!(page.contains("리베레토가 받지 않았어요(weirdcode). | HTTP 422 | nope"), "{page}");
        assert!(
            page.contains(r#"data-lib="again" data-id="9">다시 보내기"#) && page.contains(r#"data-lib="cancel" data-id="9">보내기 취소"#)
        );
        let done = j(
            r#"{"id": 7, "item_id": 42, "state": "done", "title": "t", "body": "b", "answer": "accepted", "url": "https://lib.example/admin/d7"}"#,
        );
        let resends = j(r#"[{"item_id": 42, "send": 7, "changed": true}]"#);
        let (head, page) = libretto_sent(&LibSent { id: "7", row: &done, resends: &resends }, Some("lib_sent"), DAY).unwrap();
        assert_eq!(head, "보낸 글");
        assert!(!page.contains("hpill") && !page.contains("data-lib="), "{page}");
        assert!(page.contains(r#"<a href="/libretto/send/42">달라진 곳 보기</a>"#) && page.contains("리베레토로 보냈어요"));
    }

    #[test]
    fn side_follows_the_note_state() {
        let on = j(r#"{"on": true}"#);
        let null = Value::Null;
        let empty = j("[]");
        let side = |sends: &Value, resends: &Value, posts: &Value| {
            libretto_side_card(&LibSide { id: "42", state: &on, sends, resends, posts }, DAY)
        };
        let new = side(&empty, &empty, &null);
        assert!(new.contains(r#"<a class="btn" href="/libretto/send/42">"#) && new.contains("리베레토로 보내기"), "{new}");
        let stuck = side(&j(r#"[{"id": 9, "state": "retry"}]"#), &empty, &null);
        assert!(
            stuck.contains(r#"<span class="state decision">다시 보낼 차례</span>"#) && stuck.contains(r#"href="/libretto/sends/9""#),
            "{stuck}"
        );
        let posts = j(
            r#"{"answer": {"posts": [{"doc": "d7", "state": "published", "page": "https://lib.example/p/d7", "opens": 4, "published": "2026-12-27T01:00:00+00:00"}]}}"#,
        );
        let done = side(
            &j(r#"[{"id": 7, "state": "done", "done_at": "2026-12-28T01:00:00+00:00"}]"#),
            &j(r#"[{"item_id": 42, "changed": true}]"#),
            &posts,
        );
        assert!(done.contains("리베레토 공개 | 12/27 공개 | 4번 읽음 | 보낸 뒤 고침 | 글의 원본은 리베레토"), "{done}");
        assert!(
            done.contains(r#"href="/libretto/send/42">달라진 곳 보기"#) && done.contains(r#"href="https://lib.example/p/d7""#),
            "{done}"
        );
        assert_eq!(
            libretto_side_card(&LibSide { id: "42", state: &j(r#"{"on": false}"#), sends: &empty, resends: &empty, posts: &null }, DAY),
            ""
        );
    }
}
