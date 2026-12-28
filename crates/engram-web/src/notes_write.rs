//! 노트 손보기 쓰기(2026-12-28 옛 화면에서 옮김). 동작 표의 `note_new`, `version_restore`, `tag_change`, `tag_undo`,
//! `file_add`, `item_file` 이 여기로 온다(`write::run` 이 넘긴다). 모두 사람만이다(봇은 동작 표가 403 `human_only`).
//! 주인 토큰과 주인 이름표로 API 를 부른다. 옛 화면과 같은 쓰기다. API, DB 함수는 그대로다.
//!
//! - 새 노트(`POST /notes/new`): 칸 `key`, `title`, `body`, `tags`. `POST /capture` 에 노트 하나로 넣는다. 제목은 본문 첫 줄
//!   `# 제목` 이다(DB `core.title_line`): 본문이 그 줄로 시작하지 않으면 제목 칸을 첫 줄로 넣고, 둘이 다르면 제목 칸으로 그 줄을 바꾼다.
//! - 옛 버전으로 되돌리기(`POST /items/{id}/versions/{v}/restore`): 칸 `cur`(본 판). `PUT /item` 의 `body_from_version` 으로 본문만
//!   그 버전의 것으로 바꾼다(그사이 판이 바뀌면 거절). 되돌리기 전 본문도 버전으로 남는다.
//! - 태그 바꾸기(`POST /tags/change`): 칸 `op`(merge, rename, delete), `t`(고른 태그, 여럿), `to`(새 이름), `max`(거르기).
//!   `POST /tags` 에 `apply: true` 로 보낸다(주인만, `core.tag_apply`). 되돌리기(`POST /tags/ops/{op}/undo`)는 `POST /tags/undo`.
//! - 파일 올리기: 그림(png, jpeg, gif, webp, 2MB 까지)은 `POST /image`, 그 밖은 `POST /file`(10MB 까지). 바이트는 16진 글자로 넘긴다.
//!   `file_add`(`POST /files`)는 본문 칸에 붙여 넣는 스크립트가 쓰고 넣을 마크다운을 JSON 으로 준다. `item_file`
//!   (`POST /items/{id}/files`, 칸 `v`)은 스크립트 없이도 되는 양식이고 올린 파일을 본문 끝에 넣어 저장한다.
//!
//! 답: 화면 양식(HTML)은 303 으로 돌아간다(새 노트가 거절되면 친 글 그대로 양식을 다시 그린다). `.json`·`.md`(Accept)는 결과를
//! 바로 준다.

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION, VARY};
use axum::response::Response;
use engram_core::json::{Value, dumps_indent};

use crate::Web;
use crate::actions::Action;
use crate::api::{ApiFail, bearer};
use crate::format::Format;
use crate::guard::Caller;
use crate::upload::{FILE_MAX, IMAGE_MAX, MIME_MAX, UPLOAD_MAX};
use crate::views::item::{NOTE_EDIT_MAX, PREFIX, TITLE_MAX, digits, note_like};
use crate::views::notes::{max_of, tag_body, tag_fail, tag_work, tags_href};
use crate::words;

/// 거절: (상태 코드, 알림 코드).
type Fail = (u16, &'static str);

/// 해낸 것. `goto` 는 화면 양식이 돌아갈 곳, `out` 은 `.json` 의 답이다.
#[derive(Clone)]
struct Did {
    code: &'static str,
    text: String,
    goto: String,
    out: Vec<(&'static str, Value)>,
}

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    match get(v, k) {
        Some(Value::Str(x)) => x,
        _ => "",
    }
}

fn int(v: &Value, k: &str) -> Option<String> {
    match get(v, k) {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

fn field<'a>(form: &'a [(String, String)], k: &str) -> Option<&'a str> {
    form.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

fn num(v: &str) -> Value {
    Value::Int(v.to_owned())
}

fn dict(pairs: Vec<(&str, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn fail_of(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(409, w) if w == "version_conflict" => (409, "version_conflict"),
        ApiFail::Refused(409, w) if w == "source_key_reused" => (409, "key_reused"),
        ApiFail::Refused(404, _) => (404, "not_found"),
        ApiFail::Refused(403, w) if w == "not_owner" || w == "actor_mismatch" => (403, "not_owner"),
        _ => e.status(),
    }
}

/// 사람의 쓰기는 주인 이름표로 남긴다.
pub(crate) fn owner(web: &Web) -> Vec<(&'static str, Value)> {
    web.cfg.owner.as_deref().map(|o| vec![("actor", Value::str(o))]).unwrap_or_default()
}

// --- 새 노트 ---

/// `# 제목` 줄의 제목(DB `core.title_line` 과 같은 모양: # 하나, 뒤에 빈칸, 끝의 닫는 # 는 뺀다).
pub fn title_line(body: &str) -> Option<&str> {
    let first = body.split('\n').next().unwrap_or("").trim_end_matches([' ', '\t', '\r']);
    let rest = first.strip_prefix('#')?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let t = rest.trim_matches([' ', '\t']);
    let t = match t.trim_end_matches('#') {
        cut if cut.len() < t.len() && cut.ends_with([' ', '\t']) => cut.trim_end_matches([' ', '\t']),
        _ => t,
    };
    (!t.is_empty()).then_some(t)
}

/// 새 노트의 제목과 본문. 본문 첫 줄 `# 제목` 이 노트 제목이다. 제목 칸이 비었으면 그 줄을, 있으면 제목 칸을 그 줄로 쓴다.
pub fn note_text(title: &str, body: &str) -> Result<(String, String), &'static str> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let body = body.replace("\r\n", "\n");
    let body = body.trim_start_matches('\n').trim_end();
    let (title, body) = match title_line(body) {
        Some(h) if title.is_empty() || title == h => (h.to_owned(), body.to_owned()),
        Some(_) => {
            let rest = body.split_once('\n').map_or("", |(_, r)| r);
            (title.clone(), if rest.is_empty() { format!("# {title}") } else { format!("# {title}\n{rest}") })
        }
        None if title.is_empty() => return Err("empty_title"),
        None if body.is_empty() => (title.clone(), format!("# {title}")),
        None => (title.clone(), format!("# {title}\n\n{body}")),
    };
    if title.chars().count() > TITLE_MAX {
        return Err("too_long");
    }
    if body.chars().count() > NOTE_EDIT_MAX {
        return Err("too_long");
    }
    Ok((title, body))
}

/// 열쇠는 양식이 준다(같은 양식을 두 번 보내도 노트는 하나). 없으면(JSON) 여기서 만든다.
fn key_of(form: &[(String, String)]) -> Result<String, Fail> {
    match field(form, "key") {
        Some(k) if (8..=64).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric()) => Ok(k.to_owned()),
        Some(k) if !k.is_empty() => Err((400, "bad_form")),
        _ => Ok(engram_cli::ids::uuid4().replace('-', "")),
    }
}

async fn note_new(web: &Web, who: &Caller, form: &[(String, String)]) -> Result<Did, Fail> {
    let key = key_of(form)?;
    let (title, body) = note_text(field(form, "title").unwrap_or(""), field(form, "body").unwrap_or("")).map_err(|c| (422, c))?;
    let tags = crate::write::tag_list(field(form, "tags").unwrap_or(""))?;
    let mut item = vec![("kind", Value::str("note")), ("title", Value::str(&title)), ("body", Value::str(&body))];
    if !tags.is_empty() {
        item.push(("tags", Value::List(tags.iter().map(Value::str).collect())));
    }
    let mut req = vec![
        ("source_key", Value::str(format!("web:{key}"))),
        ("said_by", Value::str("user")),
        ("text", Value::str(&title)),
        ("items", Value::List(vec![dict(item)])),
    ];
    req.extend(owner(web));
    let out = web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/capture", &dict(req)).await.map_err(fail_of)?;
    let made = match get(&out, "items") {
        Some(Value::List(l)) => l.first().cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    };
    let id = int(&made, "id").ok_or((502, "api_broken"))?;
    let title = Some(s(&made, "title")).filter(|t| !t.is_empty()).unwrap_or(&title).to_owned();
    Ok(Did {
        code: "note_made",
        text: words::did("note_made", &title),
        goto: format!("{PREFIX}{id}?did=note_made"),
        out: vec![
            (
                "item",
                Value::dict([
                    ("id", Value::str(&id)),
                    ("title", Value::str(&title)),
                    ("version", Value::str(int(&made, "version").unwrap_or_else(|| "1".to_owned()))),
                ]),
            ),
            ("href", Value::str(format!("{PREFIX}{id}"))),
        ],
    })
}

/// 새 노트가 거절되면 친 글을 그대로 둔 양식을 다시 그린다.
async fn new_again(web: &Web, who: &Caller, form: &[(String, String)], status: u16, code: &'static str) -> Response {
    let draft = crate::views::notes::Draft {
        title: field(form, "title").unwrap_or("").to_owned(),
        body: field(form, "body").unwrap_or("").replace("\r\n", "\n"),
        tags: field(form, "tags").unwrap_or("").to_owned(),
    };
    let mut d = crate::views::notes::new_note(web, who, draft, Some(code));
    d.status = status;
    crate::views::fill_menu(web, who, &mut d).await;
    crate::views::render(web, &d, Format::Html)
}

// --- 옛 버전으로 되돌리기 ---

async fn restore(web: &Web, who: &Caller, id: &str, v: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    if !digits(id) || !digits(v) {
        return Err((404, "not_found"));
    }
    let cur = field(form, "cur").map(str::trim).filter(|c| digits(c)).ok_or((400, "bad_form"))?;
    let b = bearer(who, || web.cfg.owner_token());
    let item = web.api.get(b.clone(), format!("/item?id={id}")).await.map_err(fail_of)?;
    if !note_like(&item) {
        return Err((404, "not_found"));
    }
    if int(&item, "version").as_deref() != Some(cur) {
        return Err((409, "version_conflict"));
    }
    // 그 버전의 본문이 있는지 먼저 본다(없으면 API 가 빈 본문을 쓰지 않게)
    let then = web.api.get(b.clone(), format!("/item/version?id={id}&v={v}")).await.map_err(|e| match e {
        ApiFail::Refused(404, _) => (404, "version_gone"),
        e => fail_of(e),
    })?;
    if int(&then, "version").as_deref() != Some(v) || !matches!(get(&then, "body"), Some(Value::Str(_))) {
        return Err((404, "version_gone"));
    }
    let mut req = vec![
        ("id", num(id)),
        ("expected_version", num(cur)),
        ("changes", Value::Dict(Default::default())),
        ("body_from_version", num(v)),
        ("said_by", Value::str("user")),
    ];
    req.extend(owner(web));
    let out = web.api.send(b, "PUT", "/item", &dict(req)).await.map_err(fail_of)?;
    let saved = get(&out, "item").cloned().unwrap_or(Value::Null);
    let title = s(&saved, "title").to_owned();
    Ok(Did {
        code: "version_restored",
        text: words::did("version_restored", &title),
        goto: format!("{PREFIX}{id}?did=version_restored"),
        out: vec![(
            "item",
            Value::dict([
                ("id", Value::str(id)),
                ("title", Value::str(&title)),
                ("version", Value::str(int(&saved, "version").unwrap_or_default())),
            ]),
        )],
    })
}

// --- 태그 ---

fn picked(form: &[(String, String)]) -> Vec<&str> {
    form.iter().filter(|(k, _)| k == "t").map(|(_, v)| v.as_str()).collect()
}

async fn tag_change(web: &Web, who: &Caller, form: &[(String, String)]) -> Result<Did, Fail> {
    let max = max_of(field(form, "max"));
    let (op, tags, to) = tag_work(field(form, "op").unwrap_or(""), &picked(form), field(form, "to").unwrap_or("")).map_err(|c| (422, c))?;
    let b = bearer(who, || web.cfg.owner_token());
    let out = web.api.send(b, "POST", "/tags", &tag_body(web, op, &tags, to.as_deref(), true)).await.map_err(tag_fail)?;
    let n: usize = int(&out, "count").and_then(|c| c.parse().ok()).unwrap_or(0);
    let op_id = int(&out, "op_id").unwrap_or_default();
    let back = tags_href(max);
    let sep = if back.contains('?') { '&' } else { '?' };
    Ok(Did {
        code: "tag_changed",
        text: words::tag_did("tag_changed", n),
        goto: format!("{back}{sep}did=tag_changed&n={n}&undo={op_id}"),
        out: vec![("count", Value::Int(n.to_string())), ("op_id", Value::str(&op_id))],
    })
}

async fn tag_undo(web: &Web, who: &Caller, op_id: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    if !digits(op_id) {
        return Err((404, "not_found"));
    }
    let max = max_of(field(form, "max"));
    let mut req = vec![("op_id", num(op_id))];
    req.extend(owner(web));
    let out = web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/tags/undo", &dict(req)).await.map_err(tag_fail)?;
    let n: usize = int(&out, "count").and_then(|c| c.parse().ok()).unwrap_or(0);
    let back = tags_href(max);
    let sep = if back.contains('?') { '&' } else { '?' };
    Ok(Did {
        code: "tag_undone",
        text: words::tag_did("tag_undone", n),
        goto: format!("{back}{sep}did=tag_undone&n={n}"),
        out: vec![("count", Value::Int(n.to_string())), ("op_id", Value::str(op_id))],
    })
}

// --- 파일 올리기 ---

/// 올린 파일을 가리키는 짧은 값(이름, 크기, 내용의 해시). 두 번 누름을 알아보는 열쇠에 넣는다.
fn file_mark(up: &crate::upload::Upload) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    up.bytes.hash(&mut h);
    format!("{}:{}:{}:{:016x}", up.name, up.mime, up.bytes.len(), h.finish())
}

/// 올린 파일 하나: API 에 넣은 번호와 본문에 넣을 마크다운.
struct Put {
    id: String,
    kind: &'static str,
    name: String,
    markdown: String,
}

/// 링크 글에 들어가면 안 되는 대괄호는 소괄호로(옛 화면과 같다).
fn link_text(name: &str) -> String {
    name.replace('[', "(").replace(']', ")")
}

/// 양식 본문을 읽어 파일 하나와 글 칸을 꺼낸다.
async fn read_upload(req: Request) -> Result<crate::upload::Upload, Fail> {
    let ctype = req.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    let boundary = crate::upload::boundary(&ctype).ok_or((400, "bad_form"))?;
    let raw = to_bytes(req.into_body(), UPLOAD_MAX).await.map_err(|_| (413, "file_big"))?;
    // 빈 파일도 고르지 않은 것과 같다(`no_file`)
    let up =
        crate::upload::parse(&raw, &boundary, "file").map_err(|e| if e == "no_file" { (400, "file_none") } else { (400, "bad_form") })?;
    if up.bytes.len() > FILE_MAX {
        return Err((413, "file_big"));
    }
    Ok(up)
}

/// 그림이면 `/image`, 아니면 `/file` 에 넣는다.
async fn put_file(web: &Web, who: &Caller, up: &crate::upload::Upload) -> Result<Put, Fail> {
    let mime = up.mime.trim().to_ascii_lowercase();
    let image = engram_base::media::IMAGE_MIMES.contains(&mime.as_str()) && up.bytes.len() <= IMAGE_MAX;
    let name = crate::upload::file_name(&up.name);
    if !image && (name.is_empty() || name.contains(['/', '\\'])) {
        return Err((400, "file_name"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let hex = Value::str(crate::upload::hex(&up.bytes));
    let mut req = if image {
        vec![("mime", Value::str(&mime)), ("hex", hex)]
    } else {
        let mime = if mime.len() > MIME_MAX { String::new() } else { mime };
        vec![("name", Value::str(&name)), ("mime", Value::str(&mime)), ("hex", hex)]
    };
    req.extend(owner(web));
    let path = if image { "/image" } else { "/file" };
    let out = web.api.send_file(b, path, &dict(req)).await.map_err(fail_of)?;
    let id = int(&out, "id").ok_or((502, "api_broken"))?;
    if image {
        return Ok(Put { markdown: format!("![{}](/img/{id})", words::UPLOAD_PIC), id, kind: "image", name });
    }
    let name = Some(s(&out, "name")).filter(|n| !n.is_empty()).map_or(name, str::to_owned);
    Ok(Put { markdown: format!("[{}](/file/{id})", link_text(&name)), id, kind: "file", name })
}

/// 본문 칸에 붙여 넣은 파일(스크립트). 넣을 마크다운을 준다.
async fn file_add(web: &Web, who: &Caller, req: Request) -> Result<Did, Fail> {
    let up = read_upload(req).await?;
    let put = put_file(web, who, &up).await?;
    Ok(Did {
        code: "file_added",
        text: put.markdown.clone(),
        goto: String::new(),
        out: vec![
            ("id", Value::str(&put.id)),
            ("kind", Value::str(put.kind)),
            ("name", Value::str(&put.name)),
            ("markdown", Value::str(&put.markdown)),
        ],
    })
}

/// 항목 화면의 「파일 올리기」. 올린 파일을 본문 끝에 넣어 저장한다(본 판 `v` 가 지금 판이어야 한다).
async fn item_file(web: &Web, who: &Caller, id: &str, up: &crate::upload::Upload) -> Result<Did, Fail> {
    let v = up.fields.iter().find(|(k, _)| k == "v").map(|(_, v)| v.trim()).filter(|v| digits(v)).ok_or((400, "bad_form"))?.to_owned();
    let b = bearer(who, || web.cfg.owner_token());
    let item = web.api.get(b.clone(), format!("/item?id={id}")).await.map_err(fail_of)?;
    if !note_like(&item) {
        return Err((404, "not_found"));
    }
    if int(&item, "version").as_deref() != Some(v.as_str()) {
        return Err((409, "version_conflict"));
    }
    let body = crate::views::item::full_body(web, b.clone(), id, &item).await.map_err(fail_of)?.ok_or((422, "body_long"))?;
    // 넣을 줄은 이름을 빼면 몇십 자다. 넘칠 본문이면 올리기 전에 거절한다
    if body.chars().count() + crate::upload::NAME_MAX + 32 > NOTE_EDIT_MAX {
        return Err((422, "too_long"));
    }
    let put = put_file(web, who, up).await?;
    let head = body.trim_end();
    let next = if head.is_empty() { put.markdown.clone() } else { format!("{head}\n\n{}", put.markdown) };
    let mut req = vec![
        ("id", num(id)),
        ("expected_version", num(&v)),
        ("changes", dict(vec![("body", Value::str(&next))])),
        ("whole_body", Value::Bool(true)),
        ("said_by", Value::str("user")),
    ];
    req.extend(owner(web));
    let out = web.api.send(b, "PUT", "/item", &dict(req)).await.map_err(fail_of)?;
    let saved = get(&out, "item").cloned().unwrap_or(Value::Null);
    let title = s(&saved, "title").to_owned();
    Ok(Did {
        code: "uploaded",
        text: words::did("uploaded", &title),
        goto: format!("{PREFIX}{id}?did=uploaded"),
        out: vec![
            (
                "item",
                Value::dict([
                    ("id", Value::str(id)),
                    ("title", Value::str(&title)),
                    ("version", Value::str(int(&saved, "version").unwrap_or_default())),
                ]),
            ),
            ("markdown", Value::str(&put.markdown)),
        ],
    })
}

// --- 답 ---

fn json(v: &Value) -> String {
    let mut out = dumps_indent(v);
    out.push('\n');
    out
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

/// `back` 은 거절된 화면 양식이 돌아갈 곳이다(알림은 그 화면이 띄운다).
fn answer(fmt: Format, got: Result<Did, Fail>, back: &str) -> Response {
    match (fmt, got) {
        (Format::Html, Ok(d)) => see(d.goto),
        (Format::Html, Err((_, code))) => see(format!("{back}{}say={code}", if back.contains('?') { '&' } else { '?' })),
        (Format::Json, Ok(d)) => {
            let mut m = vec![("ok", Value::Bool(true)), ("did", Value::str(d.code)), ("text", Value::str(&d.text))];
            m.extend(d.out);
            reply(200, Format::Json, json(&dict(m)))
        }
        (fmt, Ok(d)) => {
            let mut md = format!("# {}\n\n", d.text);
            for (k, v) in &d.out {
                match v {
                    Value::Str(x) | Value::Int(x) => md.push_str(&format!("- {k}: {x}\n")),
                    Value::Dict(m) => {
                        let parts: Vec<String> =
                            m.iter().map(|(k, v)| format!("{k}={}", if let Value::Str(x) = v { x.as_str() } else { "" })).collect();
                        md.push_str(&format!("- {k}: {}\n", parts.join(" | ")));
                    }
                    _ => {}
                }
            }
            reply(200, fmt, md)
        }
        (Format::Json, Err((status, code))) => {
            reply(status, Format::Json, json(&Value::dict([("error", Value::str(code)), ("text", Value::str(words::reason(code)))])))
        }
        (fmt, Err((status, code))) => reply(status, fmt, format!("> {} ({code})\n", words::reason(code))),
    }
}

/// 양식 칸으로 오는 쓰기(`write::run` 이 칸을 읽어 넘긴다).
pub async fn run(web: &Web, who: &Caller, action: &'static Action, vals: &[String], form: &[(String, String)], fmt: Format) -> Response {
    let first = vals.first().map_or("", String::as_str);
    match action.name {
        "note_new" => match note_new(web, who, form).await {
            Err((status, code)) if fmt == Format::Html => new_again(web, who, form, status, code).await,
            got => answer(fmt, got, crate::notes::NEW_PATH),
        },
        "version_restore" => {
            let v = vals.get(1).map_or("", String::as_str);
            let back = if digits(first) && digits(v) {
                format!("{}?v={v}", crate::notes::versions_path(first))
            } else {
                crate::views::now::PATH.to_owned()
            };
            // 같은 판의 같은 되돌리기(두 번 누름)는 첫 되돌리기의 답을 준다
            let work = || restore(web, who, first, v, form);
            let got = match crate::once::same_form(who, action.name, &format!("{first}/{v}"), form) {
                Some(k) => web.once.again(&k, (409, "form_busy"), work).await,
                None => work().await,
            };
            answer(fmt, got, &back)
        }
        // 같은 태그 바꾸기를 두 번 누르면 둘째는 다시 하지 않고 첫째의 답(바꾼 수와 되돌리기)을 준다
        "tag_change" => {
            let k = crate::once::same_exact(who, action.name, action.path, form);
            let got = web.once.again(&k, (409, "form_busy"), || tag_change(web, who, form)).await;
            answer(fmt, got, &tags_href(max_of(field(form, "max"))))
        }
        "tag_undo" => answer(fmt, tag_undo(web, who, first, form).await, &tags_href(max_of(field(form, "max")))),
        _ => answer(fmt, Err((501, "not_built")), crate::views::now::PATH),
    }
}

/// 파일 올리기(multipart 본문, 한도가 커서 칸 읽기 전에 넘긴다).
pub async fn upload(web: &Web, who: &Caller, action: &'static Action, vals: &[String], req: Request, fmt: Format) -> Response {
    let first = vals.first().map_or("", String::as_str);
    match action.name {
        // 스크립트가 부른다. 화면 양식으로 와도 돌아갈 곳이 없어 JSON 으로 답한다
        "file_add" => {
            let fmt = if fmt == Format::Md { fmt } else { Format::Json };
            answer(fmt, file_add(web, who, req).await, crate::views::now::PATH)
        }
        "item_file" => {
            if !digits(first) {
                return answer(fmt, Err((404, "not_found")), crate::views::now::PATH);
            }
            let back = format!("{PREFIX}{first}?up=1");
            // 같은 판에 같은 파일을 두 번 올리면(두 번 누름) 둘째는 다시 하지 않고 첫째의 답을 준다. 그대로 하면 판이 어긋나
            // 「다른 곳에서 먼저 바뀌었다」가 떠서 제 첫째가 된 것을 거절로 보였다
            let got = match read_upload(req).await {
                Ok(up) => {
                    let mut f = up.fields.clone();
                    f.push(("file".to_owned(), file_mark(&up)));
                    match crate::once::same_form(who, action.name, first, &f) {
                        Some(k) => web.once.again(&k, (409, "form_busy"), || item_file(web, who, first, &up)).await,
                        None => item_file(web, who, first, &up).await,
                    }
                }
                Err(e) => Err(e),
            };
            answer(fmt, got, &back)
        }
        _ => answer(fmt, Err((501, "not_built")), crate::views::now::PATH),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_line_reads_like_the_db() {
        assert_eq!(title_line("# 아침 생각\n본문"), Some("아침 생각"));
        assert_eq!(title_line("#  아침 #  \n"), Some("아침"));
        assert_eq!(title_line("#아침"), None);
        assert_eq!(title_line("## 아침"), None);
        assert_eq!(title_line("본문\n# 아침"), None);
        assert_eq!(title_line("# C#"), Some("C#"));
    }

    #[test]
    fn note_text_puts_the_title_on_the_first_line() {
        assert_eq!(note_text("아침", "글"), Ok(("아침".into(), "# 아침\n\n글".into())));
        assert_eq!(note_text(" 아침  생각 ", ""), Ok(("아침 생각".into(), "# 아침 생각".into())));
        assert_eq!(note_text("", "\n# 아침\r\n글\n"), Ok(("아침".into(), "# 아침\n글".into())));
        assert_eq!(note_text("저녁", "# 아침\n글"), Ok(("저녁".into(), "# 저녁\n글".into())));
        assert_eq!(note_text("아침", "# 아침\n글"), Ok(("아침".into(), "# 아침\n글".into())));
        assert_eq!(note_text("", "글만"), Err("empty_title"));
        assert_eq!(note_text(&"가".repeat(TITLE_MAX + 1), ""), Err("too_long"));
        assert_eq!(note_text("아침", &"가".repeat(NOTE_EDIT_MAX)), Err("too_long"));
        assert_eq!(link_text("a[1].pdf"), "a(1).pdf");
    }
}
