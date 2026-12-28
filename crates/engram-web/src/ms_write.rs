//! 원고 쓰기(2026-12-28 옛 화면 `/write` 에서 옮김). 동작 표의 `ms_*` 가 여기로 온다(`write::run` 이 넘긴다).
//!
//! 모두 사람만이다(봇은 동작 표가 403 `human_only`, 이 맥 안 문과 확인하지 않은 기기는 보기만). 주인 토큰과 주인 이름표로 API 를
//! 부른다. 지우기는 없다(되돌릴 수 없다).
//!
//! - 새 글(`POST /write/{원고}/add`): 칸 `title`, `kind`(scene, chapter, episode), `place`(원고나 장), `key`(다시 눌러도 하나).
//!   넣을 곳은 차례가 보인 곳만 받는다(`ms::places`). 회차는 원고 안 가장 큰 회차 번호 다음 번호를 단다(옛 화면과 같다).
//!   API `POST /ms/add`. 장면과 회차는 새 글 화면으로, 장은 차례로 간다.
//! - 옮기기(`POST /write/{원고}/{글}/move`): 칸 `to` = `<부모>-<이 글 앞|end>`. 글 화면이 보인 곳만 받는다(`ms::read_slot`: 글 자신과
//!   그 아래, 시트 아래로는 못 간다). API `POST /ms/move`.
//! - 고치기(`POST /write/{원고}/{글}`): 칸 `v`(읽은 판), `title`, `synopsis`, `scene_status`, `include`, `body`. 지금 값과 다른 것만
//!   `PUT /item` 으로 보낸다. 틀 칸(props)은 읽은 props 에 바뀐 칸만 얹어 통째로 보낸다(옛 화면 `for_ms` 와 같다). 본문은 4만 자까지,
//!   다섯 쪽까지 이어 읽은 본문과 견준다(`whole_body`). 화면 양식이 거절되면 친 글을 그대로 둔 양식을 다시 그린다.
//!
//! - 스냅샷 저장, 이름 바꾸기, 되돌리기: `ms_snap` 이 맡는다(경로의 셋째 값이 스냅샷).
//!
//! 답: 화면 양식(HTML)은 303 으로 그 화면에 돌아가 알림을 띄운다. `.json`·`.md`(Accept)는 결과를 바로 준다.

use axum::body::Body;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION, VARY};
use axum::response::Response;
use engram_core::json::{Value, dumps_indent};

use crate::Web;
use crate::actions::Action;
use crate::api::{ApiFail, bearer};
use crate::format::Format;
use crate::guard::Caller;
use crate::ledger::{get, id, list, s};
use crate::ms;
use crate::views::ms::{Ask, Draft, PIECE_TYPE, digits};
use crate::words;

/// 거절: (상태 코드, 알림 코드).
pub(crate) type Fail = (u16, &'static str);

#[derive(Clone)]
pub(crate) struct Did {
    pub code: &'static str,
    /// 돌아갈 화면.
    pub to: String,
    /// 만들었거나 고친 글.
    pub item: String,
}

pub(crate) fn field<'a>(form: &'a [(String, String)], k: &str) -> Option<&'a str> {
    form.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

pub(crate) fn num(v: &str) -> Value {
    Value::Int(v.to_owned())
}

pub(crate) fn dict(pairs: Vec<(&str, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

pub(crate) fn fail_of(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(409, w) if w == "version_conflict" => (409, "version_conflict"),
        ApiFail::Refused(400, w) if w == "not_manuscript" => (404, "not_found"),
        ApiFail::Refused(404, _) => (404, "not_found"),
        ApiFail::Refused(_, w) if w == "long_body_cut" => (409, "ms_body_long"),
        ApiFail::Refused(_, w) if w.starts_with("invalid_change") || w == "invalid_link" => (409, "ms_bad_place"),
        ApiFail::Refused(403, w) if w == "not_owner" || w == "actor_mismatch" => (403, "not_owner"),
        _ => e.status(),
    }
}

pub(crate) fn owner(web: &Web, body: &mut Vec<(&str, Value)>) {
    if let Some(o) = web.cfg.owner.as_deref() {
        body.push(("actor", Value::str(o)));
    }
}

pub(crate) async fn tree(web: &Web, who: &Caller, book: &str) -> Result<Value, Fail> {
    web.api.get(bearer(who, || web.cfg.owner_token()), format!("/ms/tree?id={book}")).await.map_err(fail_of)
}

fn root_title(tree: &Value) -> String {
    get(tree, "root").map_or("", |r| s(r, "title")).to_owned()
}

/// 열쇠: 글자와 숫자, `-`, 64자까지.
pub(crate) fn key_ok(k: &str) -> bool {
    !k.is_empty() && k.len() <= 64 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

async fn add(web: &Web, who: &Caller, book: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    if !digits(book) {
        return Err((404, "not_found"));
    }
    let title = field(form, "title").unwrap_or("").trim();
    if title.is_empty() {
        return Err((400, "ms_need_title"));
    }
    if title.chars().count() > ms::TITLE_MAX {
        return Err((400, "bad_form"));
    }
    let kind = field(form, "kind").and_then(|k| ms::NEW_ROLES.iter().find(|r| **r == k)).ok_or((400, "ms_bad_kind"))?;
    let place = field(form, "place").filter(|p| digits(p)).ok_or((400, "bad_form"))?;
    let key = field(form, "key").filter(|k| key_ok(k)).ok_or((400, "bad_form"))?;
    let t = tree(web, who, book).await?;
    let rows = list(&t, "items");
    if !ms::places(rows, (book, &root_title(&t))).iter().any(|(v, _)| v == place) {
        return Err((409, "ms_bad_place"));
    }
    let mut body = vec![
        ("said_by", Value::str("user")),
        ("parent", num(place)),
        ("title", Value::str(title)),
        ("role", Value::str(*kind)),
        ("source_key", Value::Str(format!("web-ms-{key}"))),
    ];
    if *kind == "episode" {
        body.push(("props", dict(vec![("episode_no", Value::int(ms::next_episode(rows)))])));
    }
    owner(web, &mut body);
    let out = web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/ms/add", &dict(body)).await.map_err(fail_of)?;
    let made = get(&out, "item").map(|i| id(i, "id")).filter(|i| digits(i)).ok_or((502, "api_broken"))?;
    let to = if *kind == "chapter" { ms::book_path(book) } else { ms::piece_path(book, &made) };
    Ok(Did { code: "ms_added", to, item: made })
}

async fn moving(web: &Web, who: &Caller, book: &str, at: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    if !digits(book) || !digits(at) {
        return Err((404, "not_found"));
    }
    let to = field(form, "to").ok_or((400, "bad_form"))?;
    let t = tree(web, who, book).await?;
    let (parent, before) = ms::read_slot(list(&t, "items"), book, at, to).ok_or((409, "ms_bad_place"))?;
    let mut body = vec![("id", num(at)), ("parent", num(&parent)), ("before", before.as_deref().map_or(Value::Null, num))];
    owner(web, &mut body);
    web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/ms/move", &dict(body)).await.map_err(fail_of)?;
    Ok(Did { code: "ms_moved", to: ms::piece_path(book, at), item: at.to_owned() })
}

/// 틀 칸 하나를 읽은 props 에 얹는다. 빈 값은 그 칸을 지운다. 바뀌었으면 참.
fn put_prop(props: &mut indexmap::IndexMap<String, Value>, k: &str, v: &str) -> bool {
    let was = match props.get(k) {
        Some(Value::Str(x)) => x.as_str(),
        _ => "",
    };
    if was == v {
        return false;
    }
    if v.is_empty() {
        props.shift_remove(k);
    } else {
        props.insert(k.to_owned(), Value::str(v));
    }
    true
}

async fn save(web: &Web, who: &Caller, book: &str, at: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    if !digits(book) || !digits(at) {
        return Err((404, "not_found"));
    }
    let v = field(form, "v").filter(|v| digits(v)).ok_or((400, "bad_form"))?;
    let b = bearer(who, || web.cfg.owner_token());
    let (t, item) = tokio::join!(tree(web, who, book), web.api.get(b.clone(), format!("/item?id={at}")));
    let t = t?;
    if !list(&t, "items").iter().any(|r| id(r, "id") == at) {
        return Err((404, "ms_not_in_book"));
    }
    let item = item.map_err(fail_of)?;
    if s(&item, "type") != PIECE_TYPE {
        return Err((409, "ms_not_piece"));
    }
    let version = id(&item, "version");
    if version != v {
        return Err((409, "version_conflict"));
    }
    let mut changes: Vec<(&str, Value)> = Vec::new();
    if let Some(title) = field(form, "title").map(str::trim) {
        if title.is_empty() {
            return Err((400, "ms_need_title"));
        }
        if title.chars().count() > ms::TITLE_MAX {
            return Err((400, "bad_form"));
        }
        if title != s(&item, "title") {
            changes.push(("title", Value::str(title)));
        }
    }
    let mut props = match get(&item, "props") {
        Some(Value::Dict(m)) => m.clone(),
        _ => indexmap::IndexMap::new(),
    };
    let mut touched = false;
    if let Some(x) = field(form, "synopsis") {
        let x = x.replace("\r\n", "\n");
        let x = x.trim();
        if x.chars().count() > ms::SYNOPSIS_MAX {
            return Err((400, "bad_form"));
        }
        touched |= put_prop(&mut props, "synopsis", x);
    }
    if let Some(x) = field(form, "scene_status") {
        if !x.is_empty() && !ms::STATUSES.contains(&x) {
            return Err((400, "bad_form"));
        }
        touched |= put_prop(&mut props, "scene_status", x);
    }
    if let Some(x) = field(form, "include") {
        // 넣기는 기본이라 칸을 비운다(옛 글에 「포함」이 적혀 있으면 그대로 둔다)
        let now = match props.get("include") {
            Some(Value::Str(w)) if w == ms::INCLUDE_OUT => ms::INCLUDE_OUT,
            _ => ms::INCLUDE_IN,
        };
        match x {
            _ if x == now => {}
            ms::INCLUDE_OUT => touched |= put_prop(&mut props, "include", ms::INCLUDE_OUT),
            ms::INCLUDE_IN => touched |= put_prop(&mut props, "include", ""),
            _ => return Err((400, "bad_form")),
        }
    }
    if touched {
        changes.push(("props", Value::Dict(props)));
    }
    let mut whole = false;
    if let Some(body) = field(form, "body") {
        let body = body.replace("\r\n", "\n");
        if body.chars().count() > ms::BODY_MAX {
            return Err((422, "ms_too_long"));
        }
        // 화면이 고친 본문은 다섯 쪽까지 이어 읽은 전체다. 더 길거나 다 읽지 못하면 고치지 않는다(뒤를 잃지 않게)
        let read = crate::views::item::reading(web, b.clone(), at, &item, 1).await.map_err(fail_of)?;
        if read.page.is_some() {
            return Err((409, "ms_body_long"));
        }
        if read.seam_fail {
            return Err((409, "ms_body_seam"));
        }
        if body != read.body {
            changes.push(("body", Value::Str(body)));
            whole = true;
        }
    }
    let page = ms::piece_path(book, at);
    if changes.is_empty() {
        return Ok(Did { code: "ms_unchanged", to: page, item: at.to_owned() });
    }
    let mut body = vec![("id", num(at)), ("expected_version", num(&version)), ("changes", dict(changes)), ("said_by", Value::str("user"))];
    if whole {
        body.push(("whole_body", Value::Bool(true)));
    }
    owner(web, &mut body);
    web.api.send(b, "PUT", "/item", &dict(body)).await.map_err(|e| match &e {
        ApiFail::Refused(_, w) if w == "invalid_props" || w == "invalid_type" || w.starts_with("invalid_change") => (422, "bad_form"),
        _ => fail_of(e),
    })?;
    Ok(Did { code: "ms_saved", to: page, item: at.to_owned() })
}

fn reply(status: u16, fmt: Format, text: String) -> Response {
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header(CONTENT_TYPE, fmt.content_type())
        .header(VARY, "Accept")
        .body(Body::from(text))
        .unwrap()
}

fn see(location: String) -> Response {
    Response::builder().status(StatusCode::SEE_OTHER).header(LOCATION, location).body(Body::empty()).unwrap()
}

/// 돌아갈 주소에 알림 칸 하나를 붙인다(주소에 이미 물음이 있으면 `&`).
fn with_code(to: &str, k: &str, code: &str) -> String {
    let sep = if to.contains('?') { '&' } else { '?' };
    format!("{to}{sep}{k}={code}")
}

fn json(v: &Value) -> String {
    let mut out = dumps_indent(v);
    out.push('\n');
    out
}

/// 고치기가 거절되면 친 글을 그대로 둔 양식을 다시 그린다. 글을 못 읽으면 보통 거절 페이지다.
async fn save_again(web: &Web, who: &Caller, book: &str, at: &str, form: &[(String, String)], status: u16, code: &'static str) -> Response {
    let draft = Draft {
        title: field(form, "title").map(str::to_owned),
        synopsis: field(form, "synopsis").map(|x| x.replace("\r\n", "\n")),
        status: field(form, "scene_status").map(str::to_owned),
        include: field(form, "include").map(str::to_owned),
        body: field(form, "body").map(|x| x.replace("\r\n", "\n")),
    };
    let ask = Ask { did: None, say: None };
    let mut d = crate::views::ms::piece_page(web, who, book, at, &ask, Some(&draft)).await;
    if d.error.is_none() && d.fail_mut().is_none() {
        d.status = status;
        d.toast = Some(crate::doc::Toast { code, text: words::ms_say(code).to_owned(), warn: true, undo: None });
    } else if let Some(f) = d.fail_mut() {
        // 글을 다시 그리지 못했으면(API 가 꺼짐 등) 친 글을 거절 페이지에 남긴다
        let shown = [("title", words::MS_F_TITLE, false), ("synopsis", words::MS_F_SYNOPSIS, true), ("body", words::MS_F_BODY, true)];
        f.kept = Some(crate::doc::Kept::of(ms::piece_path(book, at), form, &shown));
    }
    crate::views::fill_menu(web, who, &mut d).await;
    crate::views::render(web, &d, Format::Html)
}

/// 검사를 지난 원고 쓰기 하나. `vals` 는 경로의 `{이름}` 값(원고, 글), `form` 은 받은 칸이다.
pub async fn run(web: &Web, who: &Caller, action: &'static Action, vals: &[String], form: &[(String, String)], fmt: Format) -> Response {
    // 모듈을 끄면 화면처럼 쓰기도 없다
    if !crate::views::ms::on(web) {
        return crate::views::render(web, &crate::doc::Doc::fail(404, "not_found", None), fmt);
    }
    let book = vals.first().map_or("", String::as_str);
    let at = vals.get(1).map_or("", String::as_str);
    let snap = vals.get(2).map_or("", String::as_str);
    let snaps = crate::ms_snap::WRITES.contains(&action.name);
    let got = match action.name {
        "ms_add" => add(web, who, book, form).await,
        name if crate::ms_lib::WRITES.contains(&name) => crate::ms_lib::act(web, who, name, book, at, form).await,
        // 스냅샷 저장은 API 에 열쇠가 없어 두 번 누르면 같은 스냅샷이 둘 생긴다. 양식 열쇠로 한 번만 한다
        "ms_snap" => {
            web.once.made(action.name, form, (409, "form_busy"), || crate::ms_snap::act(web, who, "ms_snap", book, at, snap, form)).await
        }
        name if snaps => crate::ms_snap::act(web, who, name, book, at, snap, form).await,
        "ms_move" => moving(web, who, book, at, form).await,
        "ms_save" => match match crate::once::same_form(who, action.name, &ms::piece_path(book, at), form) {
            // 같은 판의 같은 양식(두 번 누름)은 첫 저장의 답을 준다
            Some(k) => web.once.again(&k, (409, "form_busy"), || save(web, who, book, at, form)).await,
            None => save(web, who, book, at, form).await,
        } {
            // 화면 양식은 친 글을 잃지 않게 양식을 다시 그린다
            Err((status, code)) if fmt == Format::Html && digits(book) && digits(at) => {
                return save_again(web, who, book, at, form, status, code).await;
            }
            got => got,
        },
        _ => Err((501, "not_built")),
    };
    // 거절되면 그 화면(스냅샷 쓰기는 스냅샷 화면, 글이 있으면 글, 없으면 차례)으로 돌아간다. 주소에는 읽은 값만 넣는다
    let back = match (digits(book), digits(at)) {
        (true, true) if snaps => crate::ms_snap::back(book, at, snap),
        (true, true) => ms::piece_path(book, at),
        (true, false) => ms::book_path(book),
        _ => crate::views::ms::PATH.to_owned(),
    };
    // 새 글·시트·스냅샷 이름이 API 에 닿지 못하면 친 제목과 이름을 「다시 저장」 양식으로 남긴다
    if let (Format::Html, Err((status, code)), "ms_add" | "ms_sheet_add" | "ms_snap" | "ms_snap_name") = (fmt, &got, action.name) {
        let vs: Vec<&str> = vals.iter().map(String::as_str).collect();
        let shown = [("title", words::MS_F_TITLE, false), ("label", words::MS_F_SNAP_NAME, false)];
        if let Some(mut d) = action.path_with(&vs).and_then(|to| crate::doc::Doc::kept(*status, code, to, form, &shown)) {
            crate::views::fill_menu(web, who, &mut d).await;
            return crate::views::render(web, &d, Format::Html);
        }
    }
    match (fmt, got) {
        (Format::Html, Ok(d)) => see(with_code(&d.to, "did", d.code)),
        (Format::Html, Err((_, code))) => see(with_code(&back, "say", code)),
        (Format::Json, Ok(d)) => reply(
            200,
            Format::Json,
            json(&Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str(d.code)),
                ("text", Value::str(words::ms_did(d.code, ""))),
                ("item", num(&d.item)),
                ("href", Value::str(&d.to)),
            ])),
        ),
        (fmt, Ok(d)) => reply(200, fmt, format!("# {}\n\n[{}]({})\n", words::ms_did(d.code, ""), d.to, crate::ledger::md_href(&d.to))),
        (Format::Json, Err((status, code))) => {
            reply(status, Format::Json, json(&Value::dict([("error", Value::str(code)), ("text", Value::str(words::ms_say(code)))])))
        }
        (fmt, Err((status, code))) => reply(status, fmt, format!("> {} ({code})\n", words::ms_say(code))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn props_change_only_what_moved() {
        let mut p = indexmap::IndexMap::new();
        p.insert("role".to_owned(), Value::str("scene"));
        p.insert("synopsis".to_owned(), Value::str("앞"));
        assert!(!put_prop(&mut p, "synopsis", "앞"));
        assert!(put_prop(&mut p, "synopsis", ""));
        assert!(!p.contains_key("synopsis"));
        assert!(put_prop(&mut p, "scene_status", "초고"));
        assert_eq!(p.get("role"), Some(&Value::str("scene")), "다른 칸은 그대로");
        assert!(key_ok("ab-12") && !key_ok("") && !key_ok("a b") && !key_ok(&"a".repeat(65)));
        let r = |st: u16, w: &str| fail_of(ApiFail::Refused(st, w.to_owned()));
        assert_eq!(r(409, "version_conflict"), (409, "version_conflict"));
        assert_eq!(r(422, "long_body_cut"), (409, "ms_body_long"));
        assert_eq!(r(400, "not_manuscript"), (404, "not_found"));
    }
}
