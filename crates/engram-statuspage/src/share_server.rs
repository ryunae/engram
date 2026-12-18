//! `engram-share`. 노트 공유 링크의 공개 쪽이다. 링크를 받은 사람(인터넷 손님)이 여는 곳이라 화면 서버와 따로 돈다.
//!
//! - 127.0.0.1 의 한 포트(설정 `share_url`, 보통 `http://127.0.0.1:8770`)만 듣는다. 바깥에는 Tailscale Funnel 이 `/s` 경로만 잇는다.
//! - GET·HEAD 를 받는다. 경로는 `/s/<토큰>`(글), `/s/<토큰>/img/<n>`(그림), `/s/-/share.css`(모양), `/s/-/icon.png`(탭 아이콘) 넷뿐이다.
//!   Funnel 이 앞의 `/s` 를 떼고 넘겨도 되게 `/<토큰>` 꼴도 받는다. 나머지는 모두 같은 404 다.
//! - 받는 링크(`share.view` 의 kind 가 form)는 글 대신 스크립트 없는 HTML 폼을 보인다. `POST /s/<토큰>` 이 그 한 줄을 받는다.
//!   본문은 16KB 까지, `application/x-www-form-urlencoded` 와 `application/json` 만, 다른 사이트에서 온 보내기는 거절한다. 받으면 303 으로 돌려보낸다.
//!   JSON 은 커넥터가 없는 봇이나 앱이 보내는 길이다. 칸 이름을 키로 한 객체 하나(`{"이름": "홍길동", "인원": 2}`)를 받고, 칸 차례로 바꾸는 것은
//!   `share.submit` 이 한다(배열은 칸이 바뀌면 조용히 어긋나서 받지 않는다). 답도 JSON 이다(`{"ok": true}`, 못 받으면 `{"ok": false, "error": …}`).
//!   CORS 헤더는 달지 않는다. 다른 사이트의 브라우저 스크립트는 JSON 을 보내기 전 묻는 요청(OPTIONS)에서 막힌다.
//!   값 검사와 양 제한은 DB 함수 `share.submit` 이 한다(이 서버가 뚫려도 건너뛰지 못한다). 받은 줄은 이 서버가 다시 읽지 못한다.
//! - 주인이 의견 칸을 켠 읽는 링크(`share.view` 에 fields 가 있고 open 이 참)는 글 끝에 같은 폼을 한 칸 붙인다. 보내는 길과 한도는 받는 링크와 같다.
//!   남이 보낸 의견은 이 화면에 보이지 않는다. 주인이 노트에 넣고 다시 내보내야 글에 나온다.
//! - DB 에는 공개 전용 역할(`[share] user`, 보통 engram_share)로 붙는다. 그 역할은 `share.view`·`share.image`·`share.submit` 만 부를 수 있다
//!   (`engram/share-role.sql`). 표와 다른 스키마(확장 함수가 있는 `public` 포함)는 못 쓴다. 그래서 이 서버가 뚫려도 다른 노트·첨부·장부에 닿지 못한다.
//! - 없는 링크, 끊은 링크, 끝난 링크는 구별하지 않고 같은 404 다. 토큰은 로그에 남기지 않는다.
//!   `share.view` 가 글을 내줄 때마다 열어 본 횟수를 하나 올린다. 요청한 쪽의 주소나 기기는 어디에도 적지 않는다.
//!   보낸 뒤 돌아온 화면(`?sent`)은 `share.view` 를 부르지 않아 세지 않는다.
//! - 응답마다 noindex, no-referrer, no-store, nosniff, 다른 사이트 안에 못 넣기, 이 서버 밖으로 아무것도 못 부르는 CSP 를 단다.
//! - 본문은 화면과 같은 `mdhtml` 로 그린다. `[[링크]]` 는 글자로, 이 서버 안 주소(`/file/…`, `/item/…`)를 가리키는 링크는 글자만 남긴다.

use std::convert::Infallible;
use std::io::Write as _;
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use engram_core::json::Value;
use engram_core::pg::Pg;
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;

use crate::mdhtml;
use crate::v::e;

const USAGE: &str = "usage: engram-share [-h] --config CONFIG [--port PORT] [--db NAME]";
/// 링크 토큰은 32바이트를 URL 글자 base64 로 적은 43자다(`engram-api` `share.rs`).
const TOKEN_LEN: usize = 43;
/// 공유본 하나의 그림은 50장까지다(마이그레이션 087).
const MAX_IMAGE: u32 = 50;
/// 켜질 때 한 번 본다. 이 역할이 `share.submit` 을 부를 수 있는가(`t`/`f`). 함수가 아직 없으면(마이그레이션 전) 오류라 조용히 지나간다.
const GRANT_CHECK: &str = "select has_function_privilege('share.submit(text, jsonb)', 'execute')";
const HEADER_WAIT: Duration = Duration::from_secs(10);
const ACCEPT_WAIT: Duration = Duration::from_millis(200);

/// 모든 응답에 붙는다. 그림과 모양은 이 서버에서만, 스크립트·글꼴·폼·틀 넣기는 아무 데서도 안 된다.
const CSP: &str = "default-src 'none'; img-src 'self'; style-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
/// 폼이 그려진 화면(받는 링크, 의견 칸을 켠 읽는 링크)에만 붙는다. 폼은 이 서버로만 보낸다.
const CSP_FORM: &str = "default-src 'none'; img-src 'self'; style-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
/// 보내기 본문의 끝(16KB). 넘으면 413.
const POST_MAX: usize = 16 * 1024;
/// 폼 칸은 20개까지다(마이그레이션 097). 칸 이름은 `f0`…`f19`.
const MAX_FIELDS: usize = 20;
const CSS_PATH: &str = "/s/-/share.css";
/// 탭 아이콘. 페이지가 이 주소를 가리키지 않으면 브라우저가 `/favicon.ico` 를 찾다가 404 를 낸다(Funnel 은 `/s` 만 잇는다).
const ICON_PATH: &str = "/s/-/icon.png";
const ICON: &[u8] = include_bytes!("../../../engram/static/favicon-32.png");

/// 화면과 같은 색·글자 크기 변수에 공유 쪽 모양을 붙인다. 글꼴 파일은 싣지 않는다(이 서버에 없고 CSP 가 막는다).
fn css() -> String {
    const TOKENS: &str = include_str!("../../../engram/static/tokens.css");
    const SHARE: &str = include_str!("../assets/share.css");
    let tokens: String = TOKENS.lines().filter(|l| !l.starts_with("@font-face")).map(|l| format!("{l}\n")).collect();
    format!("{tokens}{SHARE}")
}

#[derive(Debug, PartialEq)]
enum Route {
    Css,
    Icon,
    Page(String),
    Image(String, u32),
    Missing,
}

fn token_ok(t: &str) -> bool {
    t.len() == TOKEN_LEN && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn route(path: &str) -> Route {
    if path == CSS_PATH || path == "/-/share.css" {
        return Route::Css;
    }
    if path == ICON_PATH || path == "/-/icon.png" {
        return Route::Icon;
    }
    let rest = path.strip_prefix("/s/").or_else(|| path.strip_prefix('/')).unwrap_or("");
    let parts: Vec<&str> = rest.split('/').collect();
    match parts.as_slice() {
        [t] if token_ok(t) => Route::Page((*t).to_owned()),
        [t, "img", n] if token_ok(t) && !n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit()) => match n.parse::<u32>() {
            Ok(n) if (1..=MAX_IMAGE).contains(&n) => Route::Image((*t).to_owned(), n),
            _ => Route::Missing,
        },
        _ => Route::Missing,
    }
}

fn sha_hex(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// 이 서버 안 주소(`/`로 시작)를 가리키는 링크는 여는 태그와 닫는 태그를 떼고 글자만 남긴다.
/// 공유본에서는 `/file/…`·`/item/…` 같은 주소가 열리지 않으니 누를 것을 남기지 않는다. 바깥 주소(https)는 그대로다.
fn drop_local_links(html: &str) -> String {
    const OPEN: &str = "<a href=\"/";
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(OPEN) {
        out.push_str(&rest[..at]);
        let after = &rest[at..];
        let Some(gt) = after.find('>') else {
            out.push_str(after);
            return out;
        };
        let inner = &after[gt + 1..];
        match inner.find("</a>") {
            Some(close) => {
                out.push_str(&inner[..close]);
                rest = &inner[close + 4..];
            }
            None => {
                out.push_str(inner);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 공유본 본문(마크다운)을 HTML 로. 사본 그림 주소 `/share-img/<n>` 을 화면 변환기가 아는 `/img/<n>` 으로 돌려 그린 뒤
/// 이 링크의 그림 주소로 바꾼다. 변환기는 글자 안의 따옴표를 바꿔 쓰니 `<img src="/img/` 는 그림 태그에서만 나온다.
fn body_html(body: &str, token: &str) -> String {
    let text = body.replace("/share-img/", "/img/");
    // 제목 id 는 노트 화면과 같다(주소 끝 #절로 그 자리에 간다)
    let html = mdhtml::render_doc(&text, None, false, false).0;
    // 바깥 링크는 새 탭으로 연다(읽던 글이 남는다). 변환기는 바깥 주소에만 rel 을 달고, 글자 안의 따옴표는 바꿔 쓴다
    let html = html.replace(" rel=\"noopener noreferrer\">", " target=\"_blank\" rel=\"noopener noreferrer\">");
    label_cells(&drop_local_links(&html.replace("<img src=\"/img/", &format!("<img src=\"/s/{token}/img/"))))
}

/// 표의 칸마다 그 칸의 머리 글을 `data-th` 로 단다. 좁은 화면에서 표를 줄마다 카드로 보일 때 칸 이름으로 쓴다(share.css).
/// 머리 글은 태그를 뗀 글자다. 변환기가 글자 안의 꺾쇠와 따옴표를 바꿔 쓰니 `<table>`·`<th>`·`<td>` 는 표에서만 나온다.
fn label_cells(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find("<table>") {
        let end = rest[at..].find("</table>").map_or(rest.len(), |e| at + e);
        let (table, after) = (&rest[at..end], &rest[end..]);
        let heads: Vec<String> = table
            .split("<th>")
            .skip(1)
            .map(|h| {
                let mut text = String::new();
                let mut tag = false;
                for c in h.split("</th>").next().unwrap_or("").chars() {
                    match c {
                        '<' => tag = true,
                        '>' => tag = false,
                        '"' if !tag => text.push_str("&quot;"),
                        c if !tag => text.push(c),
                        _ => {}
                    }
                }
                text
            })
            .collect();
        out.push_str(&rest[..at]);
        for (r, row) in table.split("<tr>").enumerate() {
            if r > 0 {
                out.push_str("<tr>");
            }
            for (n, cell) in row.split("<td>").enumerate() {
                if n > 0 {
                    match heads.get(n - 1).filter(|h| !h.is_empty()) {
                        Some(h) => out.push_str(&format!("<td data-th=\"{h}\">")),
                        None => out.push_str("<td>"),
                    }
                }
                out.push_str(cell);
            }
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// 공유 화면 맨 위 자리. 본문이 그림 한 줄로 시작하면 그 그림이 커버(제목 위)가 되고,
/// 그다음(또는 맨 처음) 블록이 한 줄짜리 인용(`> 글`, 알림 상자 아님)이면 그 글이 한 줄 소개(제목 아래)가 된다.
/// `(커버 줄, 소개 글, 나머지 본문)`. 노트 화면은 이 자리를 쓰지 않는다(글은 그대로 보인다).
fn top(body: &str) -> (Option<&str>, Option<&str>, &str) {
    // 첫 블록이 한 줄이면 `(그 줄, 그 뒤)`
    fn one(s: &str) -> Option<(&str, &str)> {
        let s = s.trim_start_matches('\n');
        let (line, after) = s.split_once('\n').unwrap_or((s, ""));
        (after.is_empty() || after.starts_with('\n')).then_some((line.trim(), after))
    }
    let (mut cover, mut lead, mut rest) = (None, None, body);
    if let Some((line, after)) = one(rest).filter(|(l, _)| l.starts_with("![") && l.ends_with(')') && l.matches("![").count() == 1) {
        (cover, rest) = (Some(line), after);
    }
    fn quote(l: &str) -> Option<&str> {
        l.strip_prefix('>').map(str::trim).filter(|t| !t.is_empty() && !t.starts_with("[!") && !t.starts_with('>'))
    }
    if let Some((text, after)) = one(rest).and_then(|(line, after)| Some((quote(line)?, after))) {
        (lead, rest) = (Some(text), after);
    }
    (cover, lead, rest)
}

fn shell(title: &str, inner: &str) -> String {
    format!(
        "<!doctype html><html lang=\"ko\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex, nofollow, noarchive\"><meta name=\"referrer\" content=\"no-referrer\">\
         <title>{}</title><link rel=\"stylesheet\" href=\"{CSS_PATH}\"><link rel=\"icon\" href=\"{ICON_PATH}\" type=\"image/png\"></head><body><main class=\"share\">{inner}</main></body></html>",
        e(title)
    )
}

fn page_html(view: &Value, token: &str) -> String {
    let get = |k: &str| match view {
        Value::Dict(m) => m.get(k),
        _ => None,
    };
    let title = match get("title") {
        Some(Value::Str(s)) => s.as_str(),
        _ => "",
    };
    let body = match get("body") {
        Some(Value::Str(s)) => s.as_str(),
        _ => "",
    };
    let until = match get("expires_at") {
        Some(Value::Str(s)) if s.len() >= 10 => format!("<p class=\"until\">{}까지 열리는 링크예요.</p>", e(&s[..10])),
        _ => String::new(),
    };
    if matches!(get("kind"), Some(Value::Str(k)) if k == "form") {
        let fields = match get("fields") {
            Some(Value::List(f)) => f.as_slice(),
            _ => &[],
        };
        let open = matches!(get("open"), Some(Value::Bool(true)));
        let until = until.replace("열리는", "받는");
        let inner = if open { form_html(fields, token) } else { "<p class=\"sent\">마감했어요. 더 받지 않아요.</p>".to_owned() };
        return shell(title, &format!("<h1>{}</h1>{until}{inner}", e(title)));
    }
    // 노트 화면처럼 본문 첫 줄이 제목과 같은 제목 줄이면 비운다(제목이 두 번 나오지 않고, 그 아래 그림과 인용이 맨 위 자리에 든다)
    let body = mdhtml::without_title_line(body, title);
    let (cover, lead, body) = top(&body);
    // 커버와 소개도 본문과 같은 변환기를 거친다(그림 주소 바꾸기, 글자 바꿔 쓰기)
    let cover = cover
        .map(|c| body_html(c, token))
        .filter(|h| h.starts_with("<p><img ") || h.starts_with("<p class=\"cover\"><img "))
        .map_or(String::new(), |h| format!("<div class=\"cover\">{h}</div>"));
    let lead = lead.map_or(String::new(), |l| body_html(l, token).replacen("<p>", "<p class=\"lead\">", 1));
    let say = if open_form(view) { say_html(get("fields"), token) } else { String::new() };
    let text = |k: &str| match get(k) {
        Some(Value::Str(s)) => Some(s.as_str()),
        _ => None,
    };
    let end = end_html(text("edited_at"), text("expires_at"));
    shell(title, &format!("{cover}<h1>{}</h1>{lead}<article class=\"md\">{}</article>{end}{say}", e(title), body_html(body, token)))
}

/// 글 끝의 작은 한 줄: 「12/17 06:40 고침 | 12/24까지 열림」. 고친 때는 이 사본이 뜬 노트 판이 저장된 때다(`share.view` 의 edited_at).
/// 시각은 DB 가 준 글자(`2026-12-17T06:40:12+09:00`)에서 그대로 잘라 쓴다. 끝나는 해가 고친 해와 다르면 해도 적는다.
fn end_html(edited: Option<&str>, expires: Option<&str>) -> String {
    fn day(s: &str) -> Option<String> {
        Some(format!("{}/{}", s.get(5..7)?.parse::<u8>().ok()?, s.get(8..10)?.parse::<u8>().ok()?))
    }
    let edited = edited.and_then(|s| Some((s, format!("{} {} 고침", day(s)?, s.get(11..16)?))));
    let expires = expires.and_then(|s| {
        let year = if edited.as_ref().is_some_and(|(e, _)| e.get(..4) == s.get(..4)) { String::new() } else { format!("{}/", s.get(..4)?) };
        Some(format!("{year}{}까지 열림", day(s)?))
    });
    let parts: Vec<String> = edited.map(|(_, t)| t).into_iter().chain(expires).collect();
    if parts.is_empty() { String::new() } else { format!("<p class=\"until end\">{}</p>", e(&parts.join(" | "))) }
}

/// 이 화면에 폼이 그려지는가. 받는 링크와 의견 칸을 켠 읽는 링크는 `share.view` 가 open 을 준다(마감 전이고 받을 줄이 남았을 때 참).
fn open_form(view: &Value) -> bool {
    matches!(view, Value::Dict(m) if matches!(m.get("open"), Some(Value::Bool(true))))
}

/// 읽는 링크 끝의 의견 칸. 칸은 받는 링크와 같은 폼이다(`share.comment_open` 이 단 「의견」 한 칸).
fn say_html(fields: Option<&Value>, token: &str) -> String {
    let Some(Value::List(fields)) = fields else { return String::new() };
    format!(
        "<section class=\"say\"><h2>의견 남기기</h2><p class=\"until\">보낸 의견은 이 글을 쓴 사람만 봐요.</p>{}</section>",
        form_html(fields, token)
    )
}

/// 받는 링크의 폼. 칸 이름은 차례 번호(`f0`, `f1`, …)라 칸 제목에 어떤 글자가 와도 된다. 브라우저 검사(required, maxlength, type)는
/// 편의일 뿐이고 진짜 검사는 `share.submit` 이 한다.
fn form_html(fields: &[Value], token: &str) -> String {
    let mut out = format!("<form class=\"form\" method=\"post\" action=\"/s/{token}\" accept-charset=\"utf-8\">");
    for (i, f) in fields.iter().take(MAX_FIELDS).enumerate() {
        let Value::Dict(m) = f else { continue };
        let text = |k: &str| match m.get(k) {
            Some(Value::Str(s)) => s.as_str(),
            _ => "",
        };
        let req = if matches!(m.get("required"), Some(Value::Bool(true))) { " required" } else { "" };
        let input = match text("format") {
            "longtext" => format!("<textarea name=\"f{i}\" rows=\"4\" maxlength=\"2000\"{req}></textarea>"),
            "number" => format!("<input name=\"f{i}\" type=\"number\" step=\"any\" inputmode=\"decimal\"{req}>"),
            "date" => format!("<input name=\"f{i}\" type=\"date\"{req}>"),
            "select" => {
                let opts: String = match m.get("options") {
                    Some(Value::List(o)) => o
                        .iter()
                        .filter_map(|x| if let Value::Str(s) = x { Some(format!("<option>{}</option>", e(s))) } else { None })
                        .collect(),
                    _ => String::new(),
                };
                format!("<select name=\"f{i}\"{req}><option value=\"\">고르기</option>{opts}</select>")
            }
            _ => format!("<input name=\"f{i}\" type=\"text\" maxlength=\"500\"{req}>"),
        };
        let must = if req.is_empty() { "" } else { " <span class=\"must\">꼭 적어 주세요</span>" };
        out.push_str(&format!("<label><span class=\"l\">{}{must}</span>{input}</label>", e(text("name"))));
    }
    out.push_str("<button type=\"submit\">보내기</button></form>");
    out
}

/// 보낸 뒤와 못 받았을 때의 화면. 남이 넣은 줄은 어디에도 보이지 않는다.
fn note_html(head: &str, line: &str, token: Option<&str>) -> String {
    let back = token.map_or(String::new(), |t| format!("<p><a href=\"/s/{t}\">돌아가기</a></p>"));
    shell(head, &format!("<h1>{}</h1><p class=\"sent\">{}</p>{back}", e(head), e(line)))
}

/// `application/x-www-form-urlencoded` 의 한 조각. `+` 는 빈칸, `%XX` 는 바이트. UTF-8 이 아니면 `None`.
fn unquote(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' => {
                out.push(u8::from_str_radix(s.get(i + 1..i + 3)?, 16).ok()?);
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// 보내기 본문에서 `f0`…`f19` 를 차례대로 꺼낸다. 가장 큰 번호까지의 글자 배열(JSON)이다. 다른 이름은 버린다.
/// 제어 글자는 줄 바꿈과 탭만 남긴다(DB 의 jsonb 는 NUL 을 못 담는다).
fn form_values(body: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(body).ok()?;
    let mut vals: Vec<String> = Vec::new();
    for pair in text.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let Some(i) = k.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()).filter(|i| *i < MAX_FIELDS) else { continue };
        if vals.len() <= i {
            vals.resize(i + 1, String::new());
        }
        vals[i] = unquote(v)?.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
    }
    Some(engram_core::json::dumps(&Value::List(vals.into_iter().map(Value::Str).collect()), true, false))
}

/// JSON 보내기 본문: 칸 이름을 키로 한 객체 하나. 값은 글자나 숫자(글자로 바꾼다), null 은 빈 칸이다. 키가 20개를 넘거나 다른 값이면 `None`.
/// 칸 이름과 맞추는 것은 `share.submit` 이 한다. 제어 글자는 폼처럼 줄 바꿈과 탭만 남긴다.
fn json_values(body: &[u8]) -> Option<String> {
    let Ok(Value::Dict(m)) = engram_core::json::loads_bytes(body) else { return None };
    if m.len() > MAX_FIELDS {
        return None;
    }
    let mut out = indexmap::IndexMap::new();
    for (k, v) in m {
        let v = match v {
            Value::Str(s) => s,
            Value::Int(n) => n,
            Value::Float(f) => f.to_string(),
            Value::Null => String::new(),
            _ => return None,
        };
        out.insert(k, Value::Str(v.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()));
    }
    Some(engram_core::json::dumps(&Value::Dict(out), true, false))
}

/// 다른 사이트에서 온 보내기인가. 브라우저가 붙이는 `Sec-Fetch-Site` 가 있으면 same-origin 만, 없으면 `Origin` 의 호스트가 `Host` 와 같아야 한다.
/// 둘 다 없는 요청(옛 브라우저, curl)은 받는다. 이 서버에는 로그인이 없어 남의 브라우저를 빌려 얻을 것이 없고, 양은 DB 가 막는다.
fn cross_site(h: &hyper::HeaderMap) -> bool {
    let get = |k: &str| h.get(k).and_then(|v| v.to_str().ok());
    if let Some(site) = get("sec-fetch-site") {
        return site != "same-origin";
    }
    match (get("origin"), get("host")) {
        (Some(o), Some(host)) => o.split_once("://").is_none_or(|(_, rest)| !rest.eq_ignore_ascii_case(host)),
        (Some(_), None) => true,
        (None, _) => false,
    }
}

fn missing_html() -> String {
    shell("없는 링크", "<h1>없는 링크예요</h1><p class=\"until\">링크가 틀렸거나, 공유가 끝났거나, 주인이 공유를 끊었어요.</p>")
}

fn hex_bytes(hex: &str) -> Option<Vec<u8>> {
    if hex.len() % 2 == 1 {
        return None;
    }
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()).collect()
}

const IMAGE_MIMES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

struct Got {
    code: StatusCode,
    mime: &'static str,
    body: Vec<u8>,
    /// 폼 화면(CSP 가 이 서버로 보내기를 푼다)
    form: bool,
    /// 303 으로 돌려보낼 곳
    to: Option<String>,
}

impl Got {
    fn html(code: StatusCode, body: String) -> Got {
        Got { code, mime: "text/html; charset=utf-8", body: body.into_bytes(), form: false, to: None }
    }
}

fn respond(got: Got) -> Response<Full<Bytes>> {
    let mut b = Response::builder()
        .status(got.code)
        .header("Content-Type", got.mime)
        .header("Content-Security-Policy", if got.form { CSP_FORM } else { CSP })
        .header("X-Robots-Tag", "noindex, nofollow, noarchive")
        .header("Referrer-Policy", "no-referrer")
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header("X-Frame-Options", "DENY")
        .header("Cross-Origin-Resource-Policy", "same-origin")
        .header("Server", "engram-share");
    if got.code == StatusCode::METHOD_NOT_ALLOWED {
        b = b.header("Allow", "GET, HEAD, POST");
    }
    if let Some(to) = &got.to {
        b = b.header("Location", to);
    }
    b.body(Full::new(Bytes::from(got.body))).unwrap_or_else(|_| Response::new(Full::new(Bytes::new())))
}

struct App {
    pg: Pg,
}

/// 한 요청에서 길을 고르는 데 쓰는 것.
struct Ask<'a> {
    method: &'a Method,
    path: &'a str,
    query: Option<&'a str>,
    headers: &'a hyper::HeaderMap,
    /// 읽은 본문. 읽다가 끝(`DRAIN_MAX`)을 넘었으면 `None`.
    body: Option<&'a [u8]>,
}

/// DB 를 못 읽으면 `None`. 링크가 없으면 `Some(Null)`.
async fn ask(app: &App, sql: &str) -> Option<Value> {
    let out = app.pg.scalar(sql).await.ok()?;
    if out.is_empty() {
        return Some(Value::Null);
    }
    engram_core::json::loads(&out).ok()
}

/// `POST /s/<토큰>`: 받는 링크에 한 줄 넣기.
async fn post(app: &App, a: &Ask<'_>) -> Got {
    let missing = || Got::html(StatusCode::NOT_FOUND, missing_html());
    let Route::Page(token) = route(a.path) else { return missing() };
    let kind = a.headers.get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("");
    let kind = kind.split(';').next().unwrap_or("").trim();
    let json = kind.eq_ignore_ascii_case("application/json");
    // 못 받은 까닭. 폼이면 사람이 읽는 화면, JSON 이면 까닭 이름 하나
    let note = |code: StatusCode, head: &str, line: &str, error: &str| {
        if json {
            let body = format!(r#"{{"ok": false, "error": "{error}"}}"#);
            Got { code, mime: "application/json", body: body.into_bytes(), form: false, to: None }
        } else {
            Got::html(code, note_html(head, line, Some(&token)))
        }
    };
    if cross_site(a.headers) {
        return note(
            StatusCode::FORBIDDEN,
            "못 받았어요",
            "다른 사이트에서 온 보내기는 받지 않아요. 링크를 직접 열어 보내 주세요.",
            "cross_site",
        );
    }
    if !json && !kind.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
        return note(StatusCode::UNSUPPORTED_MEDIA_TYPE, "못 받았어요", "이 화면의 칸으로만 보낼 수 있어요.", "unsupported");
    }
    let Some(body) = a.body.filter(|b| b.len() <= POST_MAX) else {
        return note(StatusCode::PAYLOAD_TOO_LARGE, "못 받았어요", "글이 너무 길어요. 줄여서 다시 보내 주세요.", "too_long");
    };
    let Some(vals) = (if json { json_values(body) } else { form_values(body) }) else {
        return note(StatusCode::UNPROCESSABLE_ENTITY, "못 받았어요", "읽을 수 없는 글자가 있어요.", "bad");
    };
    let sql = format!("select share.submit('{}', {}::jsonb)", sha_hex(&token), engram_core::pg::lit_str(&vals));
    let out = match ask(app, &sql).await {
        None if json => return note(StatusCode::SERVICE_UNAVAILABLE, "", "", "down"),
        None => return Got::html(StatusCode::SERVICE_UNAVAILABLE, shell("잠시 뒤에", "<h1>잠시 뒤에 다시 보내 주세요</h1>")),
        Some(Value::Dict(m)) => m,
        Some(_) if json => return note(StatusCode::NOT_FOUND, "", "", "not_found"),
        Some(_) => return missing(),
    };
    if matches!(out.get("ok"), Some(Value::Bool(true))) {
        if json {
            return Got { code: StatusCode::OK, mime: "application/json", body: br#"{"ok": true}"#.to_vec(), form: false, to: None };
        }
        // 새로 고쳐도 다시 보내지지 않게 돌려보낸다
        let mut got = Got::html(StatusCode::SEE_OTHER, String::new());
        got.to = Some(format!("/s/{token}?sent"));
        return got;
    }
    match out.get("error") {
        Some(Value::Str(x)) if x == "closed" => note(StatusCode::CONFLICT, "마감했어요", "더 받지 않아요.", "closed"),
        Some(Value::Str(x)) if x == "full" => note(StatusCode::CONFLICT, "마감했어요", "받을 수 있는 줄을 다 받았어요.", "full"),
        Some(Value::Str(x)) if x == "busy" => {
            note(StatusCode::TOO_MANY_REQUESTS, "잠시 뒤에", "지금은 많이 들어오고 있어요. 1분 뒤에 다시 보내 주세요.", "busy")
        }
        _ => note(StatusCode::UNPROCESSABLE_ENTITY, "못 받았어요", "칸에 맞지 않는 값이 있어요. 돌아가서 다시 적어 주세요.", "bad"),
    }
}

async fn answer(app: &App, a: &Ask<'_>) -> (Got, &'static str) {
    let (method, path) = (a.method, a.path);
    if method == Method::POST {
        return (post(app, a).await, "post");
    }
    if method != Method::GET && method != Method::HEAD {
        return (Got::html(StatusCode::METHOD_NOT_ALLOWED, String::new()), "method");
    }
    let down = || Got::html(StatusCode::SERVICE_UNAVAILABLE, shell("잠시 뒤에", "<h1>잠시 뒤에 다시 열어 주세요</h1>"));
    let missing = || Got::html(StatusCode::NOT_FOUND, missing_html());
    match route(path) {
        Route::Css => {
            (Got { code: StatusCode::OK, mime: "text/css; charset=utf-8", body: css().into_bytes(), form: false, to: None }, "css")
        }
        Route::Icon => (Got { code: StatusCode::OK, mime: "image/png", body: ICON.to_vec(), form: false, to: None }, "icon"),
        Route::Missing => (missing(), "missing"),
        // 보낸 뒤 돌아온 화면은 DB 를 읽지 않는다. `share.view` 를 부르면 보낸 사람과 새로 고침이 열어 본 횟수로 세어진다.
        // ponytail: 어느 토큰이든 같은 글을 보인다(링크가 있는지 알려 주지 않는다). 제목을 보이려면 세지 않는 읽기 함수가 있어야 한다
        // 돌아가기는 주소에 있던 토큰을 그대로 쓴다(읽는 링크의 의견이면 글로 돌아간다). 없는 토큰이면 돌아간 곳이 404 다
        Route::Page(token) if a.query == Some("sent") => {
            (Got::html(StatusCode::OK, note_html("보냈어요", "잘 받았어요. 이 창은 닫아도 돼요.", Some(&token))), "page")
        }
        Route::Page(token) => match ask(app, &format!("select share.view('{}')", sha_hex(&token))).await {
            None => (down(), "page"),
            Some(Value::Null) => (missing(), "page"),
            Some(view) => {
                // 폼이 실제로 그려질 때만(받는 링크나 의견 칸을 켠 읽는 링크이고 아직 받는 중) 이 서버로 보내기를 푼다
                (Got { form: open_form(&view), ..Got::html(StatusCode::OK, page_html(&view, &token)) }, "page")
            }
        },
        Route::Image(token, n) => match ask(app, &format!("select share.image('{}', {n})", sha_hex(&token))).await {
            None => (down(), "img"),
            Some(Value::Dict(m)) => {
                let mime = match m.get("mime") {
                    Some(Value::Str(s)) => IMAGE_MIMES.iter().copied().find(|x| x == s),
                    _ => None,
                };
                let bytes = match m.get("hex") {
                    Some(Value::Str(h)) => hex_bytes(h),
                    _ => None,
                };
                match (mime, bytes) {
                    (Some(mime), Some(body)) => (Got { code: StatusCode::OK, mime, body, form: false, to: None }, "img"),
                    _ => (missing(), "img"),
                }
            }
            Some(_) => (missing(), "img"),
        },
    }
}

/// 한 줄 로그. 토큰이 든 경로는 적지 않고 종류만 적는다.
fn log_line(method: &Method, kind: &str, code: StatusCode) {
    let _ = writeln!(std::io::stderr(), "{method} {kind} {}", code.as_u16());
}

/// 읽고 버리는 요청 본문의 끝. 넘으면 그만 읽는다(연결은 어차피 닫는다).
const DRAIN_MAX: usize = 64 * 1024;

async fn serve(app: Arc<App>, req: Request<Incoming>) -> Result<Response<Full<Bytes>>, Infallible> {
    let (head, body) = req.into_parts();
    // 본문은 보내기(POST)에만 쓰지만 늘 읽는다. 안 읽은 바이트가 남은 채 연결을 닫으면 TCP 가 RST 를 보내
    // 상대가 답을 읽기 전에 끊길 수 있다(맥에서 POST 시험이 가끔 실패하던 것)
    let body = http_body_util::Limited::new(body, DRAIN_MAX).collect().await.ok().map(http_body_util::Collected::to_bytes);
    let ask = Ask { method: &head.method, path: head.uri.path(), query: head.uri.query(), headers: &head.headers, body: body.as_deref() };
    let (got, kind) = answer(&app, &ask).await;
    log_line(&head.method, kind, got.code);
    Ok(respond(got))
}

struct Args {
    config: String,
    port: Option<u16>,
    db: Option<String>,
}

fn args(mut it: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let (mut config, mut port, mut db) = (None, None, None);
    while let Some(a) = it.next() {
        let mut val = |name: &str| it.next().ok_or(format!("argument {name}: expected one argument"));
        match a.as_str() {
            "-h" | "--help" => return Ok(None),
            "--config" => config = Some(val("--config")?),
            "--port" => port = Some(val("--port")?.parse::<u16>().map_err(|_| "argument --port: 숫자".to_owned())?),
            "--db" => db = Some(val("--db")?),
            other => return Err(format!("unrecognized arguments: {other}")),
        }
    }
    Ok(Some(Args { config: config.ok_or("the following arguments are required: --config")?, port, db }))
}

/// `[db]` 의 주소·DB 이름에 `[share]` 의 역할과 비밀번호 파일을 얹는다. 포트는 `share_url`(`http://127.0.0.1:<포트>`)이다.
/// 둘 중 하나라도 없으면 띄우지 않는다.
fn share_db(raw: &toml::Table) -> Result<(toml::Table, u16), String> {
    let url = raw.get("share_url").and_then(toml::Value::as_str).ok_or("설정에 share_url 이 없음")?;
    let port = url
        .strip_prefix("http://127.0.0.1:")
        .and_then(|p| p.trim_end_matches('/').parse::<u16>().ok())
        .filter(|p| *p > 0)
        .ok_or("설정 share_url 은 http://127.0.0.1:<포트> 만")?;
    let share = raw.get("share").and_then(toml::Value::as_table).ok_or("설정에 [share] 가 없음")?;
    let mut db = raw.get("db").and_then(toml::Value::as_table).cloned().ok_or("설정에 [db] 가 없음")?;
    for k in ["user", "password_file"] {
        let v = share.get(k).and_then(toml::Value::as_str).ok_or(format!("설정 share.{k} 가 없음"))?;
        db.insert(k.to_owned(), toml::Value::String(v.to_owned()));
    }
    Ok((db, port))
}

/// 실행 파일 `engram-share` 의 몸통.
pub fn main() -> ExitCode {
    let a = match args(std::env::args().skip(1)) {
        Ok(Some(a)) => a,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(m) => {
            eprintln!("{USAGE}\nengram-share: error: {m}");
            return ExitCode::from(2);
        }
    };
    let start = || -> Result<(Pg, u16), String> {
        let raw = engram_core::config::load_config(&a.config)?;
        let (db, port) = share_db(&raw)?;
        Ok((Pg::new(&db, a.db.as_deref())?, a.port.unwrap_or(port)))
    };
    let (pg, port) = match start() {
        Ok(x) => x,
        Err(m) => {
            eprintln!("engram-share: {m}");
            return ExitCode::from(2);
        }
    };
    let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("engram-share: {e}");
            return ExitCode::from(1);
        }
    };
    rt.block_on(async move {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = match TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("engram-share: {addr} 를 못 엶: {e}");
                return ExitCode::from(1);
            }
        };
        eprintln!("engram-share: http://{addr}/s/ 듣는 중");
        let app = Arc::new(App { pg });
        // 공개 함수가 늘면 관리자가 역할 스크립트를 다시 돌려야 한다. 빠졌으면 받는 링크가 「잠시 뒤에」만 답하니 크게 알린다
        if app.pg.scalar(GRANT_CHECK).await.is_ok_and(|o| o.trim() == "f") {
            eprintln!("engram-share: 경고: 이 DB 역할이 share.submit 을 부를 수 없어요. 받는 링크가 줄을 못 받아요. engram/share-role.sql 을 다시 돌려 주세요");
        }
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                tokio::time::sleep(ACCEPT_WAIT).await;
                continue;
            };
            let app = app.clone();
            tokio::spawn(async move {
                let service = hyper::service::service_fn(move |req| serve(app.clone(), req));
                let mut conn = hyper::server::conn::http1::Builder::new();
                conn.keep_alive(false).timer(TokioTimer::new()).header_read_timeout(HEADER_WAIT);
                let _ = conn.serve_connection(TokioIo::new(stream), service).await;
            });
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJ0123-_x";

    #[test]
    fn routes_are_few() {
        assert_eq!(T.len(), 43);
        assert_eq!(route(&format!("/s/{T}")), Route::Page(T.into()));
        assert_eq!(route(&format!("/{T}")), Route::Page(T.into()), "Funnel 이 /s 를 떼고 넘긴 꼴");
        assert_eq!(route(&format!("/s/{T}/img/1")), Route::Image(T.into(), 1));
        assert_eq!(route(&format!("/s/{T}/img/50")), Route::Image(T.into(), 50));
        assert_eq!(route("/s/-/share.css"), Route::Css);
        assert_eq!(route("/s/-/icon.png"), Route::Icon);
        assert_eq!(route("/-/icon.png"), Route::Icon, "Funnel 이 /s 를 떼고 넘긴 꼴");
        // 페이지가 아이콘 주소를 스스로 가리켜서 브라우저가 /favicon.ico 를 찾지 않는다. 그 주소는 여전히 없다
        assert!(shell("t", "").contains(r#"<link rel="icon" href="/s/-/icon.png" type="image/png">"#));
        assert!(ICON.starts_with(b"\x89PNG"));
        for p in [
            "/".to_owned(),
            "/s/".to_owned(),
            "/s".to_owned(),
            format!("/s/{T}/"),
            format!("/s/{T}x"),
            format!("/s/{}", &T[1..]),
            format!("/s/{T}/img/0"),
            format!("/s/{T}/img/51"),
            format!("/s/{T}/img/01x"),
            format!("/s/{T}/img/"),
            format!("/s/{T}/file/1"),
            format!("/s/{}", T.replace('a', "%")),
            "/s/../api/item".to_owned(),
            "/api/items".to_owned(),
            "/img/1".to_owned(),
            "/favicon.ico".to_owned(),
            "/s/-/icon.ico".to_owned(),
        ] {
            assert_eq!(route(&p), Route::Missing, "{p}");
        }
    }

    #[test]
    fn body_keeps_only_this_share() {
        let body = "앞 ![그림](/share-img/2) [[다른 노트]] [[#12]] [파일](/file/7) [글](/item/3) [바깥](https://a.b/c)";
        let html = body_html(body, T);
        assert!(html.contains(&format!("<img src=\"/s/{T}/img/2\" alt=\"그림\"")), "{html}");
        for word in ["다른 노트", "#12", "파일", "글"] {
            assert!(html.contains(word), "{word}: {html}");
        }
        assert!(!html.contains("href=\"/"), "이 서버 안 주소 링크가 남으면 안 된다: {html}");
        assert!(html.contains("<a href=\"https://a.b/c\" target=\"_blank\" rel=\"noopener noreferrer\">바깥</a>"), "새 탭: {html}");
        // 글자로 적은 꺾쇠와 따옴표는 그대로 글자다
        let html = body_html("<script>alert(1)</script> \"<img src=\"/img/1\">\"", T);
        assert!(!html.contains("<script") && !html.contains("<img"), "{html}");
    }

    #[test]
    fn local_links_lose_only_the_tag() {
        assert_eq!(drop_local_links("a <a href=\"/file/1\">b</a> c <a href=\"/item/2\">d</a>"), "a b c d");
        assert_eq!(drop_local_links("<a href=\"https://x.y\">z</a>"), "<a href=\"https://x.y\">z</a>");
        assert_eq!(drop_local_links("<a href=\"/x\">끝 없음"), "끝 없음");
    }

    #[test]
    fn page_shows_title_body_and_end() {
        let view =
            engram_core::json::loads(r#"{"title": "<제목>", "body": "본문", "edited_at": "2026-12-07T06:40:12.5+09:00", "expires_at": "2026-12-14T12:00:00+09:00", "images": []}"#)
                .unwrap();
        let html = page_html(&view, T);
        assert!(html.contains("<title>&lt;제목&gt;</title>") && html.contains("<h1>&lt;제목&gt;</h1>"), "{html}");
        assert!(html.contains("<p>본문</p>") && html.contains("noindex"), "{html}");
        // 고친 때와 끝나는 날은 글 끝의 한 줄이다(제목 밑이 아니다)
        assert!(html.contains("</article><p class=\"until end\">12/7 06:40 고침 | 12/14까지 열림</p>"), "{html}");
        let forever = engram_core::json::loads(r#"{"title": "t", "body": "", "expires_at": null}"#).unwrap();
        assert!(!page_html(&forever, T).contains("until"));
        assert_eq!(end_html(Some("2026-12-17T06:40:00+09:00"), None), "<p class=\"until end\">12/17 06:40 고침</p>");
        assert_eq!(
            end_html(Some("2026-12-30T23:05:00+09:00"), Some("2027-01-06T00:00:00+09:00")),
            "<p class=\"until end\">12/30 23:05 고침 | 2027/1/6까지 열림</p>"
        );
        assert_eq!(end_html(Some("이상한 값"), Some("x")), "");
    }

    #[test]
    fn page_top_has_cover_and_lead() {
        let page = |body: &str| {
            page_html(
                &engram_core::json::loads(&engram_core::json::dumps(
                    &Value::dict([("title", Value::str("t")), ("body", Value::str(body))]),
                    false,
                    false,
                ))
                .unwrap(),
                T,
            )
        };
        let html = page("![표지](/share-img/1)\n\n> 한 줄 <소개>\n\n본문");
        let cover = format!(
            "<div class=\"cover\"><p><img src=\"/s/{T}/img/1\" alt=\"표지\" loading=\"lazy\"></p></div><h1>t</h1><p class=\"lead\">한 줄 &lt;소개&gt;</p>"
        );
        // 변환기가 커버 문단에 붙이는 표시(`p.cover`, 그림 묶음 PR)는 있어도 없어도 같은 자리다
        let html = html.replace("<p class=\"cover\">", "<p>");
        assert!(html.contains(&cover) && html.contains("<article class=\"md\"><p>본문</p></article>"), "{html}");
        // 본문이 제목과 같은 제목 줄로 시작하면 그 줄은 비우고(제목은 한 번만), 그 아래 그림과 인용이 맨 위 자리에 든다
        let titled = page("# t\n\n![표지](/share-img/1)\n\n> 한 줄 <소개>\n\n본문").replace("<p class=\"cover\">", "<p>");
        assert!(titled.contains(&cover) && titled.matches("<h1").count() == 1, "{titled}");
        // 제목과 다른 제목 줄은 본문 그대로다
        assert!(page("# 다른 제목\n\n![](/share-img/1)").contains("다른 제목</h"));
        // 소개만, 커버만
        assert!(page("> 소개\n\n본문").contains("<h1>t</h1><p class=\"lead\">소개</p><article class=\"md\"><p>본문</p>"));
        assert!(page("![](/share-img/2)").contains("<article class=\"md\"></article>"));
        // 자리가 아닌 것: 알림 상자, 여러 줄 인용, 글과 붙은 그림, 본문 중간의 그림과 인용
        for body in ["> [!note] 알림", "> 가\n> 나", "![](/share-img/1)\n붙은 글", "본문\n\n![](/share-img/1)\n\n> 인용", "> > 겹"]
        {
            let html = page(body);
            assert!(!html.contains("class=\"cover\"") && !html.contains("class=\"lead\""), "{body}: {html}");
        }
    }

    #[test]
    fn table_cells_carry_their_heads() {
        let html = body_html("| 이름 | **값** \"x\" |\n|---|---|\n| 가 | 1 |\n| 나 | 2 |\n\n글 <td> `<td>`", T);
        assert!(html.contains("<thead><tr><th>이름</th><th><strong>값</strong> "), "{html}");
        assert_eq!(html.matches("<td data-th=\"이름\">").count(), 2, "{html}");
        assert_eq!(html.matches("<td data-th=\"값 &quot;x&quot;\">").count(), 2, "{html}");
        assert!(!html.contains("<td>") && html.matches("<td").count() == 4, "글자로 적은 <td> 는 그대로 글자다: {html}");
        assert_eq!(label_cells("표 없음 <p>"), "표 없음 <p>");
    }

    #[test]
    fn form_page_and_posted_values() {
        let view = engram_core::json::loads(
            r#"{"title": "조사", "body": "", "kind": "form", "open": true, "expires_at": null,
                "fields": [{"name": "<이름>", "format": "text", "required": true}, {"name": "고르기", "format": "select", "options": ["a\"b"]}]}"#,
        )
        .unwrap();
        let html = page_html(&view, T);
        assert!(
            html.contains("&lt;이름&gt; <span class=\"must\">꼭 적어 주세요</span>") && html.contains("<option>a&quot;b</option>"),
            "{html}"
        );
        assert!(html.contains("name=\"f0\"") && html.contains("name=\"f1\"") && html.contains("보내기"), "{html}");
        // 칸은 차례 번호로만 받는다. 빈 번호는 빈 글자, 모르는 이름과 20번 넘는 칸은 버린다
        assert_eq!(form_values(b"f2=c%2Bd&f0=a+b&zz=1&f20=x&f=y").as_deref(), Some(r#"["a b", "", "c+d"]"#));
        assert_eq!(form_values(b"f0=%EA%B0%80%0D%0A%EB%82%98%00%07").as_deref(), Some(r#"["\uac00\n\ub098"]"#));
        assert_eq!(form_values(b"").as_deref(), Some("[]"));
        assert_eq!((form_values(b"f0=%FF"), form_values(b"f0=%4"), form_values(&[b'f', b'0', b'=', 0xff])), (None, None, None));
    }

    #[test]
    fn json_posts_are_one_object_of_field_names() {
        // 글자·숫자·null 만, 칸 이름은 그대로 둔다(맞추는 것은 share.submit). 제어 글자는 줄 바꿈과 탭만 남긴다
        assert_eq!(
            json_values(r#"{"이름": "가\u0000나\n", "인원": 2, "값": 1.5, "빈": null}"#.as_bytes()).as_deref(),
            Some(r#"{"\uc774\ub984": "\uac00\ub098\n", "\uc778\uc6d0": "2", "\uac12": "1.5", "\ube48": ""}"#)
        );
        assert_eq!(json_values(b"{}").as_deref(), Some("{}"));
        // 배열(칸이 바뀌면 조용히 어긋난다), 객체 안의 객체, 참거짓, 깨진 JSON, 칸 21개는 안 받는다
        let many = format!("{{{}}}", (0..21).map(|i| format!(r#""k{i}": "v""#)).collect::<Vec<_>>().join(", "));
        for bad in [r#"["a"]"#, r#"{"a": {"b": 1}}"#, r#"{"a": true}"#, r#"{"a": ["b"]}"#, "{", "\"a\"", &many] {
            assert_eq!(json_values(bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn read_page_ends_with_a_comment_box_only_when_open() {
        let view = |tail: &str| {
            engram_core::json::loads(&format!(r#"{{"title": "글", "body": "본문", "kind": "read", "expires_at": null{tail}}}"#)).unwrap()
        };
        let fields = r#""fields": [{"name": "의견", "format": "longtext", "required": true}]"#;
        let on = view(&format!(r#", {fields}, "open": true"#));
        let html = page_html(&on, T);
        let at = html.find("<section class=\"say\"><h2>의견 남기기</h2>").unwrap_or_else(|| panic!("{html}"));
        assert!(html.find("<p>본문</p></article>").is_some_and(|b| b < at), "의견 칸은 글 뒤에 온다: {html}");
        assert!(html[at..].contains(&format!("<form class=\"form\" method=\"post\" action=\"/s/{T}\"")), "{html}");
        assert!(html[at..].contains("<textarea name=\"f0\" rows=\"4\" maxlength=\"2000\" required></textarea>"), "{html}");
        assert!(open_form(&on));
        // 켜지 않았거나 닫았거나 다 받은 링크는 글만 보인다
        for off in [view(""), view(&format!(r#", {fields}, "open": false"#))] {
            let html = page_html(&off, T);
            assert!(html.contains("<p>본문</p>") && !html.contains("<form") && !html.contains("의견"), "{html}");
            assert!(!open_form(&off));
        }
    }

    #[test]
    fn posts_from_other_sites_are_refused() {
        let h = |pairs: &[(&'static str, &'static str)]| {
            let mut m = hyper::HeaderMap::new();
            for (k, v) in pairs {
                m.insert(*k, hyper::header::HeaderValue::from_static(v));
            }
            m
        };
        assert!(!cross_site(&h(&[])));
        assert!(!cross_site(&h(&[("sec-fetch-site", "same-origin"), ("origin", "https://x.y")])));
        assert!(cross_site(&h(&[("sec-fetch-site", "cross-site")])) && cross_site(&h(&[("sec-fetch-site", "same-site")])));
        assert!(cross_site(&h(&[("sec-fetch-site", "none")])));
        assert!(!cross_site(&h(&[("origin", "https://Mac.example:8443"), ("host", "mac.example:8443")])));
        assert!(cross_site(&h(&[("origin", "https://evil.example"), ("host", "mac.example:8443")])));
        assert!(cross_site(&h(&[("origin", "null"), ("host", "mac.example:8443")])) && cross_site(&h(&[("origin", "https://a.b")])));
    }

    #[test]
    fn css_has_no_fonts_to_fetch() {
        let c = css();
        assert!(!c.contains("@font-face") && !c.contains("url(") && c.contains("--text-1") && c.contains(".share"), "{}", c.len());
    }

    #[test]
    fn hex_and_config() {
        assert_eq!(hex_bytes("00ff10"), Some(vec![0, 255, 16]));
        assert_eq!((hex_bytes("0"), hex_bytes("zz")), (None, None));
        let raw: toml::Table = toml::from_str(
            "share_url = \"http://127.0.0.1:8771\"\n[db]\nhost = \"127.0.0.1\"\nport = 5432\nname = \"k\"\n\
             user = \"knowledge_app\"\npassword_file = \"a\"\n[share]\nuser = \"engram_share\"\npassword_file = \"b\"\n",
        )
        .unwrap();
        let (db, port) = share_db(&raw).unwrap();
        assert_eq!(
            (db["user"].as_str(), db["password_file"].as_str(), db["name"].as_str(), port),
            (Some("engram_share"), Some("b"), Some("k"), 8771)
        );
        for bad in ["[db]\nuser = \"x\"\n", "share_url = \"http://0.0.0.0:8770\"\n[share]\nuser = \"a\"\npassword_file = \"b\"\n[db]\n"] {
            assert!(share_db(&toml::from_str(bad).unwrap()).is_err(), "{bad}");
        }
    }
}
