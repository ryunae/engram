//! 사람과 장소 쓰기(동작 표의 `who_*`, 2026-12-29 옛 화면 「사람과 장소」와 사람, 장소 페이지에서 옮김). 화면은 `views::people`.
//!
//! 옛 화면과 같은 API 를 부른다. API, DB 함수, 마이그레이션은 바꾸지 않았다.
//! - 만들기(`POST /people`): 칸 `name`(한 줄 넣기 칸은 `text`), `subkind`(person, place), 숨은 `key`. `POST /project`(열쇠 `web:<key>`).
//!   이름이 다른 곳(프로젝트, 별, 사람)과 겹치면 API 가 alias_taken 으로 거절한다.
//! - 고치기(`POST /people/<번호>`): `v`(읽은 판), `name`, `status`(틀의 상태 활성, 보관), `org`(사람만, 행 번호, 비면 없음), `memo`.
//!   바뀐 칸만 `PUT /item`(이름 title, 상태 status, 소속과 메모는 props 통째로)이다. props 는 갈아 끼우므로 온 항목의 다른 칸은 둔다.
//! - 보관 바꾸기(`POST /people/<번호>/stage`): `to`(keep 보관, live 활성), `back`. 틀에서 그 단계로 가는 첫 상태다.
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
use crate::views::people::{self, MEMO_KEY, MEMO_MAX, NAME_MAX, ORG_KEY, PATH, Who};
use crate::views::projects;
use crate::words;

/// 이 화면의 쓰기(동작 표 이름).
pub const WRITES: [&str; 3] = ["who_new", "who_set", "who_stage"];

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
        ApiFail::Refused(_, w) if w == "alias_taken" => (409, "who_name_taken"),
        ApiFail::Refused(404, _) => (404, "who_gone"),
        ApiFail::Refused(400 | 422, _) => (422, "who_bad"),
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
    if n.is_empty() || n.chars().count() > NAME_MAX { Err((422, "who_bad_name")) } else { Ok(n) }
}

/// 소속 칸: 빈 글은 없음(`None`), 숫자가 아니면 거절.
pub fn org_in(form: &[(String, String)]) -> Result<Option<String>, Fail> {
    match field(form, "org").map(str::trim) {
        None | Some("") => Ok(None),
        Some(x) if projects::digits(x) => Ok(Some(x.to_owned())),
        _ => Err((422, "who_bad_org")),
    }
}

/// 메모 칸: 줄바꿈을 맞추고 앞뒤 빈칸을 뺀다. 2천 자를 넘으면 거절.
pub fn memo_in(form: &[(String, String)]) -> Result<Option<String>, Fail> {
    let Some(m) = field(form, "memo") else { return Ok(None) };
    let m = m.replace("\r\n", "\n").trim().to_owned();
    if m.chars().count() > MEMO_MAX { Err((422, "who_bad")) } else { Ok(Some(m)) }
}

fn id_in(path_id: Option<&str>) -> Result<&str, Fail> {
    path_id.filter(|x| projects::digits(x)).ok_or((404, "not_found"))
}

/// 사람(장소) 읽기(지금 판, 틀, props). 사람과 장소가 아니면 여기서 쓰지 않는다.
async fn read(web: &Web, b: Option<String>, id: &str) -> Result<(Value, Who), Fail> {
    let page = web.api.get(b, format!("/project?id={id}")).await.map_err(fail_of)?;
    let p = get(&page, "project").cloned().unwrap_or(Value::Null);
    let who = Who::of(s(&p, "subkind")).ok_or((404, "who_gone"))?;
    Ok((p, who))
}

async fn types_of(web: &Web, b: Option<String>) -> Result<Value, Fail> {
    web.api.get(b, "/types".to_owned()).await.map_err(fail_of)
}

/// 틀에서 그 단계로 가는 첫 상태. 틀을 못 찾으면 활성(진행중), 보관이다.
fn status_for(type_name: &str, types: &Value, stage: &str) -> Option<String> {
    let rows: &[Value] = match types {
        Value::List(l) => l,
        _ => match get(types, "types") {
            Some(Value::List(l)) => l,
            _ => &[],
        },
    };
    let listed = rows.iter().find(|x| s(x, "name") == type_name).and_then(|t| match get(t, "statuses") {
        Some(Value::List(l)) if !l.is_empty() => Some(l),
        _ => None,
    });
    match listed {
        Some(l) => l.iter().find(|x| s(x, "stage") == stage).map(|x| s(x, "value").to_owned()).filter(|v| !v.is_empty()),
        None => match stage {
            "보관" => Some(people::STATUSES[1].to_owned()),
            "진행중" => Some(people::STATUSES[0].to_owned()),
            _ => None,
        },
    }
}

/// 쓰기 하나. 사람만 오고(동작 표가 봇을 막는다) 주인 토큰과 이름표로 API 를 부른다.
pub async fn act(web: &Web, who: &Caller, name: &str, path_id: Option<&str>, form: &[(String, String)]) -> Result<Done, Fail> {
    let b = bearer(who, || web.cfg.owner_token());
    match name {
        "who_new" => {
            let kind = Who::of(field(form, "subkind").unwrap_or("person")).ok_or((422, "who_bad"))?;
            let n = name_in(form)?;
            let key = key_in(form)?;
            let req = dict(vec![
                ("actor", owner(web)),
                ("source_key", Value::str(format!("web:{key}"))),
                ("name", Value::Str(n)),
                ("subkind", Value::str(kind.code())),
            ]);
            let out = web.api.send(b, "POST", "/project", &req).await.map_err(|e| match &e {
                ApiFail::Refused(409, w) if w == "source_key_reused" => (409, "form_busy"),
                ApiFail::Refused(400 | 422, w) if w != "alias_taken" => (422, "who_bad_name"),
                _ => fail_of(e),
            })?;
            let id = get(&out, "project").and_then(|p| int(p, "id")).ok_or((502, "api_broken"))?;
            Ok(("who_made", people::page_href(&id)))
        }
        "who_set" => {
            let id = id_in(path_id)?;
            let back = people::page_href(id);
            let (p, kind) = read(web, b.clone(), id).await?;
            let v = field(form, "v").unwrap_or("");
            let now = int(&p, "version").unwrap_or_default();
            if v.is_empty() || v != now {
                return Err((409, "version_conflict"));
            }
            let n = name_in(form)?;
            let status = field(form, "status").unwrap_or("").trim().to_owned();
            let org = if kind == Who::Person { org_in(form)? } else { None };
            let memo = memo_in(form)?;
            let mut changes: Vec<(&str, Value)> = Vec::new();
            if n != s(&p, "name") {
                changes.push(("title", Value::Str(n)));
            }
            if !status.is_empty() && status != s(&p, "status") {
                let types = types_of(web, b.clone()).await?;
                let t = Some(s(&p, "type")).filter(|t| !t.is_empty());
                if !people::statuses_of(t, &types).contains(&status) {
                    return Err((422, "who_bad"));
                }
                changes.push(("status", Value::Str(status)));
            }
            // 소속과 메모는 props 의 그 칸만 바꾸고 나머지 칸은 둔다(PUT /item 의 props 는 갈아 끼운다)
            let had = get(&p, "props").cloned().unwrap_or(Value::Null);
            let mut props: IndexMap<String, Value> = match &had {
                Value::Dict(m) => m.clone(),
                _ => IndexMap::new(),
            };
            let before = props.clone();
            // 소속은 다른 행을 골랐을 때만(같은 번호를 글자로 둔 옛 값은 그대로 둔다). 자기 자신은 소속이 될 수 없다
            if kind == Who::Person && field(form, "org").is_some() && people::org_id(&had) != org {
                match &org {
                    Some(o) if o == id => return Err((422, "who_bad_org")),
                    Some(o) => {
                        props.insert(ORG_KEY.to_owned(), num(o));
                    }
                    None => {
                        props.shift_remove(ORG_KEY);
                    }
                }
            }
            if let Some(m) = memo {
                if m.is_empty() {
                    props.shift_remove(MEMO_KEY);
                } else {
                    props.insert(MEMO_KEY.to_owned(), Value::Str(m));
                }
            }
            if props != before {
                changes.push(("props", Value::Dict(props)));
            }
            if changes.is_empty() {
                return Err((409, "who_same"));
            }
            let req = dict(vec![("actor", owner(web)), ("id", num(id)), ("expected_version", num(&now)), ("changes", dict(changes))]);
            web.api.send(b, "PUT", "/item", &req).await.map_err(|e| match &e {
                ApiFail::Refused(_, w) if w == "alias_taken" => (409, "who_name_taken"),
                ApiFail::Refused(_, w) if w == "invalid_props" => (422, "who_bad_org"),
                _ => fail_of(e),
            })?;
            Ok(("who_saved", back))
        }
        "who_stage" => {
            let id = id_in(path_id)?;
            let (stage, code) = match field(form, "to") {
                Some("keep") => ("보관", "who_kept"),
                Some("live") => ("진행중", "who_resumed"),
                _ => return Err((422, "who_bad")),
            };
            let back = people::back_of(field(form, "back"));
            let (p, _) = read(web, b.clone(), id).await?;
            let types = types_of(web, b.clone()).await?;
            let to = status_for(s(&p, "type"), &types, stage).ok_or((422, "who_bad"))?;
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

/// 거절이면 돌아갈 곳: 고치기는 그 양식을 다시 연 사람 화면, 만들기는 그 종류 목록, 나머지는 온 곳.
fn back_on_fail(name: &str, path_id: Option<&str>, form: &[(String, String)]) -> String {
    let page = path_id.filter(|x| projects::digits(x)).map(people::page_href);
    match (name, page) {
        ("who_set", Some(p)) => format!("{p}?edit=1"),
        ("who_new", _) => Who::of(field(form, "subkind").unwrap_or("person")).unwrap_or(Who::Person).href(),
        _ => people::back_of(field(form, "back")),
    }
}

/// 동작 표의 `who_*` 쓰기(`write::run` 이 칸을 읽어 넘긴다). 화면 양식은 돌아갈 곳으로 303(거절이면 `?say=`),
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
    // 만들기는 숨은 열쇠로 한 번만. 고치기는 판을 들어 같은 양식이면 첫째의 답을 준다. 보관 바꾸기는 같은 단계면 둘째가 빈 일이다
    let got = match action.name {
        "who_new" => web.once.made(action.name, form, (409, "form_busy"), work).await,
        "who_set" => {
            let here = path_id.map(people::page_href).unwrap_or_else(|| PATH.to_owned());
            web.once.same(who, action.name, &here, form, (409, "form_busy"), work).await
        }
        _ => work().await,
    };
    // API 에 닿지 못하면 친 글을 「다시 저장」 양식으로 남긴다
    let to = match (action.name, path_id) {
        ("who_new", _) => Some(PATH.to_owned()),
        ("who_set", Some(i)) if projects::digits(i) => Some(people::page_href(i)),
        _ => None,
    };
    if let (Format::Html, Err((status, code)), Some(to)) = (fmt, &got, to) {
        let shown: &[(&str, &'static str, bool)] = match action.name {
            "who_new" => &[("text", words::PJ_NAME, false)],
            _ => &[("name", words::PJ_NAME, false), ("status", words::PJ_STATUS, false), ("memo", words::WHO_MEMO, true)],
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
                ("text", Value::str(words::who_did(code))),
                ("href", Value::str(&back)),
            ]);
            reply(200, fmt, format!("{}\n", engram_core::json::dumps_indent(&out)))
        }
        (fmt, Ok((code, back))) => reply(200, fmt, format!("# {}\n\n- href: {back}\n", words::who_did(code))),
        (Format::Json, Err((status, code))) => {
            let out = Value::dict([("error", Value::str(code)), ("text", Value::str(words::who_say(code)))]);
            reply(status, fmt, format!("{}\n", engram_core::json::dumps_indent(&out)))
        }
        (fmt, Err((status, code))) => reply(status, fmt, format!("> {} ({code})\n", words::who_say(code))),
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
        assert_eq!(name_in(&form(&[("text", "  김   원장 ")])), Ok("김 원장".to_owned()));
        assert_eq!(name_in(&form(&[("name", "")])), Err((422, "who_bad_name")));
        assert_eq!(org_in(&form(&[("org", "")])), Ok(None));
        assert_eq!(org_in(&form(&[("org", "12")])), Ok(Some("12".to_owned())));
        assert_eq!(org_in(&form(&[("org", "가람")])), Err((422, "who_bad_org")));
        assert_eq!(memo_in(&form(&[("memo", " 화요일\r\n오전 ")])), Ok(Some("화요일\n오전".to_owned())));
        assert_eq!(memo_in(&form(&[])), Ok(None));
        assert_eq!(memo_in(&form(&[("memo", &"가".repeat(2001))])), Err((422, "who_bad")));
    }

    #[test]
    fn stage_follows_the_type_and_backs() {
        let types = engram_core::json::loads(
            r#"[{"name": "사람", "statuses": [{"value": "활성", "stage": "진행중"}, {"value": "보관", "stage": "보관"}]}]"#,
        )
        .unwrap();
        assert_eq!(status_for("사람", &types, "보관").as_deref(), Some("보관"));
        assert_eq!(status_for("사람", &types, "진행중").as_deref(), Some("활성"));
        assert_eq!(status_for("모름", &Value::Null, "보관").as_deref(), Some("보관"));
        assert_eq!(status_for("사람", &types, "완료"), None);
        assert_eq!(back_on_fail("who_set", Some("7"), &[]), "/people/7?edit=1");
        assert_eq!(back_on_fail("who_new", None, &form(&[("subkind", "place")])), "/people?kind=place");
        assert_eq!(back_on_fail("who_stage", Some("7"), &form(&[("back", "/people/7")])), "/people/7");
    }
}
