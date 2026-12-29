//! 프로젝트 쓰기(동작 표의 `project_*`, 2026-12-29 옛 화면 「분류」와 프로젝트 페이지에서 옮김). 화면은 `views::projects`.
//!
//! 옛 화면과 같은 API 를 부른다. API, DB 함수, 마이그레이션은 바꾸지 않았다.
//! - 만들기(`POST /projects`): 칸 `name`, `subkind`(project, client, repo), 숨은 `key`. `POST /project`(열쇠 `web:<key>`).
//!   이름이 다른 곳(프로젝트, 별, 사람)과 겹치면 API 가 alias_taken 으로 거절한다.
//! - 고치기(`POST /projects/<번호>`): `v`(읽은 판), `name`, `status`, `due`, `star`(여럿, 비면 뺀다), `repos`, `summary`.
//!   바뀐 칸만 `PUT /item`(이름 title, 상태 status, 마감 day, 요약 body, 저장소 props 통째로)로, 별은 바로 붙은 연결만
//!   `POST /link`(kind area)와 `POST /link/remove` 로 맞춘다. 상위 프로젝트로 붙은 별은 건드리지 않는다.
//! - 작업일지(`POST /projects/<번호>/log`): `text`, 숨은 `key`. 첫 줄이 제목인 작업일지(log, 태그 작업일지) 하나(`POST /capture`).
//! - 단계 바꾸기(`POST /projects/<번호>/stage`): `to`(hold 보류, finish 완료, resume 진행중), `back`. 틀이 있으면 그 단계로 가는
//!   틀의 첫 상태다.
//! - 계속(`POST /projects/<번호>/keep`): 검토 카드의 주 단추. 작업일지 「검토: 계속 진행」 한 줄로 마지막 기록을 오늘로 만든다.
//!
//! 지우기는 넣지 않았다(되살릴 수 없다).

use axum::body::Body;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION, VARY};
use axum::response::Response;
use engram_core::json::Value;
use indexmap::IndexMap;

use crate::Web;
use crate::actions::Action;
use crate::api::{ApiFail, bearer};
use crate::format::Format;
use crate::guard::Caller;
use crate::views::projects::{self, NAME_MAX, PATH, REPOS_KEY, REPOS_MAX, SUMMARY_MAX, Sub};
use crate::words;

/// 이 화면의 쓰기(동작 표 이름).
pub const WRITES: [&str; 5] = ["project_new", "project_set", "project_log", "project_stage", "project_keep"];
/// 작업일지 글 길이 한도(옛 화면과 같다).
pub const LOG_MAX: usize = 10000;
/// 작업일지 제목(첫 줄) 길이. 넘으면 잘라 `...` 을 붙이고 본문은 글 전체다(옛 화면과 같다).
pub const LOG_TITLE: usize = 120;
const JOURNAL: &str = "작업일지";

pub type Fail = (u16, &'static str);

/// 해낸 것: 알림 코드와 돌아갈 곳.
type Done = (&'static str, String);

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

fn dict(pairs: Vec<(&str, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn owner(web: &Web) -> Value {
    web.cfg.owner.as_deref().map_or(Value::Null, Value::str)
}

fn num(x: &str) -> Value {
    Value::Int(x.to_owned())
}

fn fail_of(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(_, w) if w == "version_conflict" => (409, "version_conflict"),
        ApiFail::Refused(_, w) if w == "alias_taken" => (409, "project_name_taken"),
        ApiFail::Refused(404, _) => (404, "project_gone"),
        ApiFail::Refused(400 | 422, _) => (422, "project_bad"),
        _ => e.status(),
    }
}

/// 양식 열쇠. 없으면(.json 으로 보낸 것) 새로 만든다.
fn key_in(form: &[(String, String)]) -> Result<String, Fail> {
    match field(form, "key") {
        Some(k) if crate::once::key_ok(k) => Ok(k.to_owned()),
        Some(k) if !k.is_empty() => Err((400, "bad_form")),
        _ => Ok(crate::once::new_key()),
    }
}

/// 이름 칸(만들기 줄은 한 줄 넣기 칸이라 `text`). 줄바꿈과 겹친 빈칸을 하나로, 비었거나 200자를 넘으면 거절.
pub fn name_in(form: &[(String, String)]) -> Result<String, Fail> {
    let n = field(form, "name").or_else(|| field(form, "text")).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() || n.chars().count() > NAME_MAX { Err((422, "project_bad_name")) } else { Ok(n) }
}

/// 마감 칸. 비면 없앰(`None`), 날짜가 아니면 거절.
pub fn due_in(form: &[(String, String)]) -> Result<Option<String>, Fail> {
    let d = field(form, "due").unwrap_or("").trim();
    if d.is_empty() {
        return Ok(None);
    }
    match d.parse::<jiff::civil::Date>() {
        Ok(x) if d.len() == 10 => Ok(Some(x.to_string())),
        _ => Err((422, "project_bad_due")),
    }
}

/// 저장소 칸(`owner/name`, 쉼표나 빈칸으로 여러 개). 비면 없앰. 옛 화면과 같은 검사다.
pub fn repos_in(form: &[(String, String)]) -> Result<Vec<String>, Fail> {
    let raw = field(form, "repos").unwrap_or("");
    let part = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    let list: Vec<String> = raw.split(|c: char| c == ',' || c.is_whitespace()).filter(|r| !r.is_empty()).map(str::to_owned).collect();
    if raw.len() > REPOS_MAX || !list.iter().all(|r| r.split_once('/').is_some_and(|(o, n)| part(o) && part(n))) {
        return Err((422, "project_bad_repos"));
    }
    Ok(list)
}

/// 고른 별(`star` 칸 여럿). 비운 칸은 빼고, 숫자가 아니면 거절.
pub fn stars_in(form: &[(String, String)]) -> Result<Vec<String>, Fail> {
    let mut out: Vec<String> = Vec::new();
    for (k, v) in form {
        if k == "star" && !v.is_empty() {
            if !projects::digits(v) {
                return Err((422, "project_bad_star"));
            }
            if !out.contains(v) {
                out.push(v.clone());
            }
        }
    }
    Ok(out)
}

/// 글을 제목과 본문으로(옛 화면과 같다). 제목은 첫 줄(120자에서 자름), 본문은 첫 줄이 잘리지 않았으면 나머지 줄, 잘렸으면 글 전체.
pub fn split_text(text: &str) -> (String, String) {
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let first = first.trim();
    if first.chars().count() > LOG_TITLE {
        let cut: String = first.chars().take(LOG_TITLE - 3).collect();
        return (format!("{}...", cut.trim_end()), text.trim().to_owned());
    }
    (first.to_owned(), rest.trim().to_owned())
}

fn id_in(path_id: Option<&str>) -> Result<&str, Fail> {
    path_id.filter(|x| projects::digits(x)).ok_or((404, "not_found"))
}

/// 프로젝트 화면 읽기(지금 판, 틀, 붙은 별). 별, 사람, 장소는 여기서 쓰지 않는다.
async fn read(web: &Web, b: Option<String>, id: &str) -> Result<Value, Fail> {
    let page = web.api.get(b, format!("/project?id={id}")).await.map_err(fail_of)?;
    let p = get(&page, "project").cloned().unwrap_or(Value::Null);
    if Sub::of(s(&p, "subkind")).is_none() {
        return Err((404, "project_gone"));
    }
    Ok(p)
}

async fn types_of(web: &Web, b: Option<String>, p: &Value) -> Result<Value, Fail> {
    if s(p, "type").is_empty() { Ok(Value::Null) } else { web.api.get(b, "/types".to_owned()).await.map_err(fail_of) }
}

/// 작업일지 한 줄(`POST /capture`). 열쇠가 같으면 API 가 한 번만 넣는다.
async fn journal(web: &Web, who: &Caller, id: &str, text: &str, title: String, body: String, key: &str) -> Result<(), Fail> {
    let mut item = vec![("kind", Value::str("log")), ("title", Value::Str(title))];
    if !body.is_empty() {
        item.push(("body", Value::Str(body)));
    }
    item.push(("tags", Value::List(vec![Value::str(JOURNAL)])));
    item.push(("project_id", num(id)));
    let req = dict(vec![
        ("actor", owner(web)),
        ("source_key", Value::str(format!("web:{key}"))),
        ("said_by", Value::str("user")),
        ("text", Value::str(text)),
        ("items", Value::List(vec![dict(item)])),
    ]);
    web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/capture", &req).await.map_err(|e| match &e {
        ApiFail::Refused(409, w) if w == "source_key_reused" => (409, "form_busy"),
        _ => fail_of(e),
    })?;
    Ok(())
}

/// 쓰기 하나. 사람만 오고(동작 표가 봇을 막는다) 주인 토큰과 이름표로 API 를 부른다.
pub async fn act(web: &Web, who: &Caller, name: &str, path_id: Option<&str>, form: &[(String, String)]) -> Result<Done, Fail> {
    let b = bearer(who, || web.cfg.owner_token());
    match name {
        "project_new" => {
            let sub = Sub::of(field(form, "subkind").unwrap_or("project")).ok_or((422, "project_bad"))?;
            let n = name_in(form)?;
            let key = key_in(form)?;
            let req = dict(vec![
                ("actor", owner(web)),
                ("source_key", Value::str(format!("web:{key}"))),
                ("name", Value::Str(n)),
                ("subkind", Value::str(sub.code())),
            ]);
            let out = web.api.send(b, "POST", "/project", &req).await.map_err(|e| match &e {
                ApiFail::Refused(409, w) if w == "source_key_reused" => (409, "form_busy"),
                ApiFail::Refused(400 | 422, w) if w != "alias_taken" => (422, "project_bad_name"),
                _ => fail_of(e),
            })?;
            let id = get(&out, "project").and_then(|p| int(p, "id")).ok_or((502, "api_broken"))?;
            Ok(("project_made", projects::page_href(&id)))
        }
        "project_set" => {
            let id = id_in(path_id)?;
            let back = projects::page_href(id);
            let p = read(web, b.clone(), id).await?;
            let v = field(form, "v").unwrap_or("");
            let now = int(&p, "version").unwrap_or_default();
            if v.is_empty() || v != now {
                return Err((409, "version_conflict"));
            }
            let n = name_in(form)?;
            let status = field(form, "status").unwrap_or("").trim().to_owned();
            let due = due_in(form)?;
            let repos = repos_in(form)?;
            let want = stars_in(form)?;
            let mut changes: Vec<(&str, Value)> = Vec::new();
            if n != s(&p, "name") {
                changes.push(("title", Value::Str(n)));
            }
            if !status.is_empty() && status != s(&p, "status") {
                let types = types_of(web, b.clone(), &p).await?;
                let t = Some(s(&p, "type")).filter(|t| !t.is_empty());
                if !projects::statuses_of(t, &types).contains(&status) {
                    return Err((422, "project_bad"));
                }
                changes.push(("status", Value::Str(status)));
            }
            let had_due = s(&p, "due").get(..10).unwrap_or("").to_owned();
            if due.as_deref().unwrap_or("") != had_due {
                changes.push(("day", due.map_or(Value::Null, Value::Str)));
            }
            // 요약과 저장소는 온 항목(요약 전체, props)과 견준다
            let summary = field(form, "summary").map(|x| x.replace("\r\n", "\n").trim().to_owned());
            if summary.as_ref().is_some_and(|x| x.chars().count() > SUMMARY_MAX) {
                return Err((422, "project_bad"));
            }
            let had_repos = projects::repos_text(get(&p, "props").unwrap_or(&Value::Null));
            let repos_changed = repos.join(", ") != had_repos;
            if summary.is_some() || repos_changed {
                let item = web.api.get(b.clone(), format!("/item?id={id}")).await.map_err(fail_of)?;
                let item = get(&item, "item").unwrap_or(&item);
                if let Some(x) = summary {
                    // 여러 쪽인 긴 요약은 양식에 없다(칸이 와도 덮지 않는다)
                    let parts = match get(item, "body_parts") {
                        Some(Value::Int(n)) => n.parse::<usize>().unwrap_or(1),
                        _ => 1,
                    };
                    if parts <= 1 && x != s(item, "body").trim() {
                        changes.push(("body", Value::Str(x)));
                    }
                }
                if repos_changed {
                    let mut props: IndexMap<String, Value> = match get(item, "props") {
                        Some(Value::Dict(m)) => m.clone(),
                        _ => IndexMap::new(),
                    };
                    if repos.is_empty() {
                        props.shift_remove(REPOS_KEY);
                    } else {
                        props.insert(REPOS_KEY.to_owned(), Value::List(repos.iter().map(Value::str).collect()));
                    }
                    changes.push(("props", Value::Dict(props)));
                }
            }
            // 별: 바로 붙은 것만 맞춘다
            let had = projects::direct_stars(&p);
            let drop: Vec<&(String, String)> = had.iter().filter(|(a, _)| !want.contains(a)).collect();
            let add: Vec<&String> = want.iter().filter(|w| !had.iter().any(|(a, _)| a == *w)).collect();
            if changes.is_empty() && drop.is_empty() && add.is_empty() {
                return Err((409, "project_same"));
            }
            if !changes.is_empty() {
                let req = dict(vec![("actor", owner(web)), ("id", num(id)), ("expected_version", num(&now)), ("changes", dict(changes))]);
                web.api.send(b.clone(), "PUT", "/item", &req).await.map_err(|e| match &e {
                    ApiFail::Refused(_, w) if w == "alias_taken" => (409, "project_name_taken"),
                    ApiFail::Refused(_, w) if w == "not_owner" => (422, "project_bad_repos"),
                    _ => fail_of(e),
                })?;
            }
            for a in add {
                let req = dict(vec![("actor", owner(web)), ("from", num(id)), ("to", num(a)), ("kind", Value::str("area"))]);
                web.api.send(b.clone(), "POST", "/link", &req).await.map_err(|e| match &e {
                    ApiFail::Refused(400 | 404 | 422, _) => (422, "project_bad_star"),
                    _ => fail_of(e),
                })?;
            }
            for (_, link) in drop {
                let req = dict(vec![("actor", owner(web)), ("id", num(link))]);
                web.api.send(b.clone(), "POST", "/link/remove", &req).await.map_err(|e| match &e {
                    ApiFail::Refused(404, _) => (404, "project_gone"),
                    _ => fail_of(e),
                })?;
            }
            Ok(("project_saved", back))
        }
        "project_log" => {
            let id = id_in(path_id)?;
            let text = field(form, "text").unwrap_or("").replace("\r\n", "\n");
            if text.trim().is_empty() {
                return Err((422, "project_empty_log"));
            }
            if text.chars().count() > LOG_MAX {
                return Err((422, "project_bad"));
            }
            read(web, b, id).await?;
            let (title, body) = split_text(&text);
            journal(web, who, id, text.trim(), title, body, &key_in(form)?).await?;
            Ok(("project_logged", projects::page_href(id)))
        }
        "project_keep" => {
            let id = id_in(path_id)?;
            read(web, b, id).await?;
            let note = words::PJ_KEEP_NOTE;
            journal(web, who, id, note, note.to_owned(), String::new(), &key_in(form)?).await?;
            Ok(("project_kept", projects::back_of(field(form, "back"))))
        }
        "project_stage" => {
            let id = id_in(path_id)?;
            let (stage, code) = match field(form, "to") {
                Some("hold") => ("보류", "project_held"),
                Some("finish") => ("완료", "project_finished"),
                Some("resume") => ("진행중", "project_resumed"),
                _ => return Err((422, "project_bad")),
            };
            let back = projects::back_of(field(form, "back"));
            let p = read(web, b.clone(), id).await?;
            let types = types_of(web, b.clone(), &p).await?;
            let t = Some(s(&p, "type")).filter(|t| !t.is_empty());
            let to = projects::status_for(t, &types, stage).ok_or((422, "project_no_stage"))?;
            if to == s(&p, "status") {
                return Ok((code, back));
            }
            let req = dict(vec![
                ("actor", owner(web)),
                ("id", num(id)),
                ("expected_version", num(&int(&p, "version").unwrap_or_default())),
                ("changes", dict(vec![("status", Value::Str(to))])),
            ]);
            web.api.send(b, "PUT", "/item", &req).await.map_err(fail_of)?;
            Ok((code, back))
        }
        _ => Err((404, "not_found")),
    }
}

// --- 답 ---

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

fn join(base: &str, k: &str, code: &str) -> String {
    format!("{base}{}{k}={code}", if base.contains('?') { '&' } else { '?' })
}

/// 거절이면 돌아갈 곳: 고치기와 작업일지는 그 양식을 다시 연 프로젝트 화면, 만들기는 그 종류 목록, 나머지는 온 곳.
fn back_on_fail(name: &str, path_id: Option<&str>, form: &[(String, String)]) -> String {
    let page = path_id.filter(|x| projects::digits(x)).map(projects::page_href);
    match (name, page) {
        ("project_set", Some(p)) => format!("{p}?edit=1"),
        ("project_log", Some(p)) => format!("{p}?log=1"),
        ("project_new", _) => Sub::of(field(form, "subkind").unwrap_or("project")).unwrap_or(Sub::Project).href(),
        _ => projects::back_of(field(form, "back")),
    }
}

/// 동작 표의 `project_*` 쓰기(`write::run` 이 칸을 읽어 넘긴다). 화면 양식은 돌아갈 곳으로 303(거절이면 `?say=`),
/// `.json`, `.md` 는 결과를 바로 준다.
pub async fn run(
    web: &Web,
    who: &Caller,
    action: &'static Action,
    path_id: Option<&str>,
    form: &[(String, String)],
    fmt: Format,
) -> Response {
    let work = || act(web, who, action.name, path_id, form);
    // 만들기, 작업일지, 계속은 숨은 열쇠로 한 번만. 고치기는 판을 들어 같은 양식이면 첫째의 답을 준다. 단계 바꾸기는 같은 단계면
    // 둘째가 빈 일이다
    let got = match action.name {
        "project_new" | "project_log" | "project_keep" => web.once.made(action.name, form, (409, "form_busy"), work).await,
        "project_set" => {
            let here = path_id.map(projects::page_href).unwrap_or_else(|| PATH.to_owned());
            web.once.same(who, action.name, &here, form, (409, "form_busy"), work).await
        }
        _ => work().await,
    };
    // API 에 닿지 못하면 친 글을 「다시 저장」 양식으로 남긴다
    let to = match (action.name, path_id) {
        ("project_new", _) => Some(PATH.to_owned()),
        (n @ ("project_set" | "project_log"), Some(i)) if projects::digits(i) => {
            Some(format!("{}{}", projects::page_href(i), if n == "project_log" { "/log" } else { "" }))
        }
        _ => None,
    };
    if let (Format::Html, Err((status, code)), Some(to)) = (fmt, &got, to) {
        let shown: &[(&str, &'static str, bool)] = match action.name {
            "project_new" => &[("text", words::PJ_NAME, false)],
            "project_log" => &[("text", words::PJ_LOG, true)],
            _ => &[
                ("name", words::PJ_NAME, false),
                ("status", words::PJ_STATUS, false),
                ("due", words::PJ_DUE, false),
                ("repos", words::PJ_REPOS, false),
                ("summary", words::PJ_SUMMARY, true),
            ],
        };
        if let Some(mut d) = crate::doc::Doc::kept(*status, code, to, form, shown) {
            crate::views::fill_menu(web, who, &mut d).await;
            return crate::views::render(web, &d, Format::Html);
        }
    }
    match (fmt, got) {
        (Format::Html, Ok((code, back))) => see(join(&back, "did", code)),
        (Format::Html, Err((_, code))) => see(join(&back_on_fail(action.name, path_id, form), "say", code)),
        (Format::Json, Ok((code, back))) => {
            let out = Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str(code)),
                ("text", Value::str(words::pj_did(code))),
                ("href", Value::str(&back)),
            ]);
            reply(200, fmt, format!("{}\n", engram_core::json::dumps_indent(&out)))
        }
        (fmt, Ok((code, back))) => reply(200, fmt, format!("# {}\n\n- href: {back}\n", words::pj_did(code))),
        (Format::Json, Err((status, code))) => {
            let out = Value::dict([("error", Value::str(code)), ("text", Value::str(words::pj_say(code)))]);
            reply(status, fmt, format!("{}\n", engram_core::json::dumps_indent(&out)))
        }
        (fmt, Err((status, code))) => reply(status, fmt, format!("> {} ({code})\n", words::pj_say(code))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    #[test]
    fn fields_are_checked_like_the_old_screen() {
        assert_eq!(name_in(&form(&[("name", "  새   프로젝트 ")])), Ok("새 프로젝트".to_owned()));
        assert_eq!(name_in(&form(&[("name", " ")])), Err((422, "project_bad_name")));
        assert_eq!(name_in(&form(&[("name", &"가".repeat(201))])), Err((422, "project_bad_name")));
        assert_eq!(due_in(&form(&[("due", "")])), Ok(None));
        assert_eq!(due_in(&form(&[("due", "2027-01-15")])), Ok(Some("2027-01-15".to_owned())));
        assert_eq!(due_in(&form(&[("due", "1월 15일")])), Err((422, "project_bad_due")));
        assert_eq!(repos_in(&form(&[("repos", "a/b, c-d/e.f")])), Ok(vec!["a/b".to_owned(), "c-d/e.f".to_owned()]));
        assert_eq!(repos_in(&form(&[("repos", " ")])), Ok(Vec::new()));
        assert_eq!(repos_in(&form(&[("repos", "ab")])), Err((422, "project_bad_repos")));
        assert_eq!(repos_in(&form(&[("repos", "a/b/c")])), Err((422, "project_bad_repos")));
        assert_eq!(stars_in(&form(&[("star", "7"), ("star", ""), ("star", "7"), ("star", "9")])), Ok(vec!["7".to_owned(), "9".to_owned()]));
        assert_eq!(stars_in(&form(&[("star", "x")])), Err((422, "project_bad_star")));
    }

    #[test]
    fn log_text_splits_like_the_old_screen() {
        assert_eq!(split_text(" 첫 \n 둘 \n"), ("첫".to_owned(), "둘".to_owned()));
        let long = format!("{} 나나나\n둘", "가".repeat(118));
        assert_eq!(split_text(&long), (format!("{}...", "가".repeat(117)), long.clone()));
        assert_eq!(back_on_fail("project_set", Some("7"), &[]), "/projects/7?edit=1");
        assert_eq!(back_on_fail("project_new", None, &form(&[("subkind", "client")])), "/projects?kind=client");
        assert_eq!(back_on_fail("project_stage", Some("7"), &form(&[("back", "/projects/7")])), "/projects/7");
        assert_eq!(join("/projects?kind=repo", "did", "project_held"), "/projects?kind=repo&did=project_held");
    }
}
