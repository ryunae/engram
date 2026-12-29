//! 리베레토 연결(모듈 `libretto`)의 화면: `/libretto`(연결 켜기·끄기, 손볼 글, 나온 글, 보낸 글), `/libretto/send/<노트>`(보낼 글 확인,
//! 고친 글 다시 보내기), `/libretto/sends/<줄>`(보낸 글 하나). 노트 곁 칸의 리베레토 칸은 [`libretto_side`] 가 그리고, 노트 화면이
//! 뜬 뒤 libretto.js 가 `/libretto/side?item=` 으로 받아 넣는다(노트 화면마다 기기를 묻지 않게).
//!
//! 리베레토 API 는 읽기도 소유자 범위라 주인 기기에서만 보이고 소유자 토큰으로 읽는다(`Ops::call_owner`). 토큰이 없거나 모자라면
//! (401·403) 그 사정을 적은 화면을 낸다. 리베레토 쪽 글 목록은 API 가 묻고 기억한다(`?fresh=1` 은 60초에 한 번만 다시 묻는다).

use super::*;

enum Page<'a> {
    Home,
    Check(&'a str),
    Sent(&'a str),
}

pub(super) fn route(c: &Ctx<'_>, path: &str) -> Option<R<Out>> {
    let page = match path {
        "/libretto" => Page::Home,
        _ => match id_in(path, "/libretto/send/") {
            Some(id) => Page::Check(id),
            None => Page::Sent(id_in(path, "/libretto/sends/")?),
        },
    };
    Some(libretto(c, page))
}

fn shown(code: u16, title: &str, body: String, refresh: bool) -> R<Out> {
    Ok(Out::Page(Drawn { code, title: title.to_owned(), body, refresh, edit: false, here: Some("/libretto"), write: false }))
}

fn libretto(c: &Ctx<'_>, page: Page<'_>) -> R<Out> {
    if !c.mine {
        return shown(403, "리베레토", pages::libretto_not_mine(), false);
    }
    match libretto_page(c, page) {
        Err(Stop::Api(Status::Code(401 | 403), _)) => shown(403, "리베레토", pages::libretto_no_token(), false),
        Err(Stop::Api(Status::Code(404), _)) => missing(),
        other => other,
    }
}

/// `?did=` 의 알림 코드. 아는 코드만.
fn did_of(qs: &Qs) -> Option<&str> {
    first(qs, "did").filter(|d| pages::LIB_DID.contains(d))
}

fn libretto_page(c: &Ctx<'_>, page: Page<'_>) -> R<Out> {
    let ops = c.ops;
    let api = |p: &str| ops.call_owner("GET", p, None);
    let now = today();
    let did = did_of(c.qs);
    match page {
        Page::Home => {
            let state = api("/libretto")?;
            let on = matches!(get(&state, "on")?, Value::Bool(true));
            // 꺼져 있으면 상태만. 켜져 있으면 손볼 글, 보낸 글, 글 목록, 고친 노트를 같이 읽고, 못 읽은 칸은 그 구역에만 알린다
            let got = if on {
                fetch_concurrently(jobs![
                    "open" => || or_on_api(api(&format!("/libretto/sends?open=1&limit={}", pages::LIB_LIST + 1)), Value::Null),
                    "sends" => || or_on_api(api(&format!("/libretto/sends?limit={}", pages::LIB_LIST * 2)), Value::Null),
                    "posts" => || or_on_api(api("/libretto/posts?fresh=1"), Value::Null),
                    "resends" => || or_on_api(api(&format!("/libretto/resends?limit={}", pages::LIB_LIST + 1)), Value::Null),
                ])?
            } else {
                Value::Dict(IndexMap::new())
            };
            let null = Value::Null;
            let pick = |k: &str| get(&got, k).unwrap_or(&null);
            let home =
                pages::LibHome { state: &state, open: pick("open"), sends: pick("sends"), posts: pick("posts"), resends: pick("resends") };
            Ok(Out::Page(Drawn {
                code: 200,
                title: "리베레토".to_owned(),
                body: pages::libretto_home(&home, did, now)?,
                refresh: true,
                edit: false,
                here: Some("/libretto"),
                write: false,
            }))
        }
        Page::Check(id) => {
            let all = first(c.qs, "all") == Some("1");
            let preview = api(&format!("/libretto/preview?id={id}"))?;
            // 받은 적이 있으면 그 글의 지금 상태(초안, 공개)에 따라 보낸 뒤 일어날 일이 다르다. 못 읽으면 어느 쪽에도 맞는 말이다
            let posts = if matches!(get(&preview, "last")?, Value::Null) {
                Value::Null
            } else {
                or_on_api(api(&format!("/libretto/posts?item={id}")), Value::Null)?
            };
            let (title, body) = pages::libretto_check(&pages::LibCheck { id, preview: &preview, posts: &posts, all }, did, now)?;
            shown(200, &title, body, false)
        }
        Page::Sent(id) => {
            let row = api(&format!("/libretto/send?id={id}"))?;
            let item = match get(&row, "item_id")? {
                Value::Int(n) => Some(n.clone()),
                _ => None,
            };
            let done = matches!(get(&row, "state")?, Value::Str(s) if s == "done");
            let resends = match item.filter(|_| done) {
                Some(item) => or_on_api(api(&format!("/libretto/resends?item={item}")), Value::Null)?,
                None => Value::Null,
            };
            let (title, body) = pages::libretto_sent(&pages::LibSent { id, row: &row, resends: &resends }, did, now)?;
            // 보내는 중이면 1분마다 새로 읽어 끝난 것을 보인다
            let refresh = matches!(get(&row, "state")?, Value::Str(s) if s == "sending" || s == "retry");
            shown(200, &title, body, refresh)
        }
    }
}

/// 노트 곁 칸의 리베레토 칸(`GET /libretto/side?item=N` 의 `html`). 연결이 꺼졌거나 노트가 아니면 빈 글이다.
/// 받은 노트면 리베레토 글 목록(그 노트의 글)을 새로 묻는다(API 가 60초에 한 번만 묻는다).
pub fn libretto_side(get_api: &(dyn Fn(&str) -> R<Value> + Sync), id: &str) -> R<String> {
    let state = get_api("/libretto")?;
    if !matches!(get(&state, "on")?, Value::Bool(true)) {
        return Ok(String::new());
    }
    let got = fetch_concurrently(jobs![
        "sends" => || or_on_api(get_api(&format!("/libretto/sends?item={id}&limit=5")), Value::Null),
        "resends" => || or_on_api(get_api(&format!("/libretto/resends?item={id}")), Value::Null),
    ])?;
    let null = Value::Null;
    let sends = get(&got, "sends").unwrap_or(&null);
    let resends = get(&got, "resends").unwrap_or(&null);
    let done = match sends {
        Value::List(rows) => rows.iter().any(|r| matches!(get(r, "state"), Ok(Value::Str(s)) if s == "done")),
        _ => false,
    };
    let posts = if done { or_on_api(get_api(&format!("/libretto/posts?item={id}&fresh=1")), Value::Null)? } else { Value::Null };
    Ok(pages::libretto_side_card(&pages::LibSide { id, state: &state, sends, resends, posts: &posts }, today()))
}
