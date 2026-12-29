//! 미리보기(`[[이름]]` 을 잇는 본문 그리기)와 빠른 열기 줄. 요청 검사는 하지 않고 `http.rs` 가 넘긴 값만 그린다.

use super::*;

/// 미리보기가 받는 글자 수. 본문 칸의 `maxlength` 와 같다.
pub(super) const PREVIEW_MAX: usize = 10_000;

/// 미리보기 한 번에 찾아보는 `[[이름]]` 수. 넘는 이름은 새 노트 링크(`/open?name=`)로 보인다.
/// ponytail: 넘는 경로 링크(`[[폴더/책]]`)는 앞 이름들이 끝 이름(`책`)으로 넣은 열쇠를 빌려 그 노트로 이어질 수 있다(지금 데이터 0건).
/// 고치려면 넘는 이름은 `wiki` 를 거치지 않고 새 노트 링크로 그린다.
pub(super) const PREVIEW_NAMES: usize = 12;

/// `[[이름]]` 이 갈 곳과 그 항목의 제목. 저장할 때와 같은 규칙(`core.name_find` exact: 제목이나 별칭이 글자까지 같은 것,
/// 없으면 폴더 경로의 마지막 조각)으로 찾아 하나일 때만 잇는다. 찾지 못하거나 API 가 답하지 않으면 새 노트 링크로 보인다.
fn name_href(get: screen::Get<'_>, name: &str) -> Option<(String, String)> {
    let found = get(&format!("/names?{}", py::urlencode(&[("q", name), ("exact", "1"), ("limit", "5")]))).ok()?;
    let [it] = items(&found).ok()? else { return None };
    let page = if matches!(at(it, "kind"), Ok(k) if crate::v::is(k, "project")) { "project" } else { "item" };
    Some((engram_core::nfc(&get_title(it)?), format!("/{page}/{}", crate::v::id_of(it, "id").ok()?)))
}

pub(super) fn get_title(it: &Value) -> Option<String> {
    match at(it, "title").ok()? {
        Value::Str(t) => Some(t.clone()),
        _ => None,
    }
}

/// 빠른 열기에서 이름이 맞는 태그를 몇 줄까지 보일지.
const GO_TAGS: usize = 5;
/// 빠른 열기의 「최근」 줄 수(기기에 두던 때와 같다).
const GO_RECENT: usize = 12;

/// 빠른 열기의 「최근」 줄 `[{href, title, kind}]`. 서버 설정에 쌓인 번호(`GET /recent`)라 어느 기기에서 열었든 같다.
/// API 가 답하지 않으면 빈 목록이다.
pub(super) fn recent_rows(get: screen::Get<'_>) -> Vec<Value> {
    let found = get("/recent").ok();
    let rows = found.as_ref().and_then(|f| items(f).ok()).unwrap_or(&[]).iter().filter_map(|it| {
        let (Ok(id), Some(title)) = (crate::v::id_of(it, "id"), get_title(it)) else { return None };
        let kind = at(it, "kind").map_or(String::new(), str_of);
        let page = if kind == "project" { "project" } else { "item" };
        Some(Value::dict([("href", Value::Str(format!("/{page}/{id}"))), ("title", Value::Str(title)), ("kind", Value::Str(kind))]))
    });
    rows.take(GO_RECENT).collect()
}

/// 빠른 열기(go.js)의 줄 `[{href, title, kind, home, line}]`. `home` 은 사는 곳(프로젝트, 없으면 영역), `line` 은 본문 한 줄이다.
/// `#태그` 로 시작하면 `#` 낱말은 태그(여럿이면 모두 붙은 노트만), 나머지는 제목·본문에서 찾을 말이다. 찾을 말이 없으면 이름에
/// 마지막 태그 글자가 든 태그 줄(`kind` tag, 그 태그의 노트 목록으로 간다)이 먼저 온다. API 가 답하지 않은 몫은 빈다.
pub(super) fn go_rows(get: screen::Get<'_>, q: &str) -> Vec<Value> {
    let text = |it: &Value, k: &str| match at(it, k) {
        Ok(Value::Str(s)) => s.clone(),
        _ => String::new(),
    };
    let row = |href: String, title: String, kind: &str, home: String, line: String| {
        Value::dict([
            ("href", Value::Str(href)),
            ("title", Value::Str(title)),
            ("kind", Value::str(kind)),
            ("home", Value::Str(home)),
            ("line", Value::Str(line)),
        ])
    };
    let mut out = Vec::new();
    let found = if q.starts_with('#') {
        let (tags, words): (Vec<&str>, Vec<&str>) = q.split_whitespace().partition(|w| w.starts_with('#'));
        let tags: Vec<&str> = tags.iter().map(|t| t.trim_start_matches('#')).filter(|t| !t.is_empty()).collect();
        let (Some(last), words) = (tags.last(), words.join(" ")) else { return out };
        if words.is_empty()
            && let Ok(known) = get("/tags")
        {
            let last = last.to_lowercase();
            let named = |t: &&Value| text(t, "tag").to_lowercase().contains(&last) && at(t, "notes").is_ok_and(|n| str_of(n) != "0");
            for t in at(&known, "tags").and_then(items).unwrap_or(&[]).iter().filter(named).take(GO_TAGS) {
                let tag = text(t, "tag");
                let home = format!("노트 {}", at(t, "notes").map_or(String::new(), str_of));
                out.push(row(format!("/notes?{}", py::urlencode(&[("tag", tag.as_str())])), format!("#{tag}"), "tag", home, String::new()));
            }
        }
        let mut pairs = vec![("kind", "note")];
        pairs.extend(tags.iter().map(|t| ("tag", *t)));
        if !words.is_empty() {
            pairs.push(("q", words.as_str()));
        }
        pairs.push(("limit", "10"));
        get(&format!("/items?{}", py::urlencode(&pairs))).ok().and_then(|v| at(&v, "items").ok().cloned())
    } else {
        get(&format!("/names?{}", py::urlencode(&[("q", q), ("limit", "10")]))).ok()
    };
    for it in found.as_ref().and_then(|f| items(f).ok()).unwrap_or(&[]) {
        let (Ok(id), Some(title)) = (crate::v::id_of(it, "id"), get_title(it)) else { continue };
        // 노트 목록(`/items`)의 줄에는 종류가 없다. 모두 노트다
        let kind = Some(text(it, "kind")).filter(|k| !k.is_empty()).unwrap_or_else(|| "note".to_owned());
        let page = if kind == "project" { "project" } else { "item" };
        let home = Some(text(it, "project")).filter(|p| !p.is_empty()).unwrap_or_else(|| text(it, "area_path"));
        out.push(row(format!("/{page}/{id}"), title, &kind, home, text(it, "excerpt")));
    }
    out
}

/// `{"text": 글}` 을 그린 `{"html": …}`. 글이 아니거나 너무 길면 400. `[[#번호]]` 와 하나로 정해지는 `[[이름]]` 은 링크가 된다.
pub(super) fn preview_of(req: &Value, get: screen::Get<'_>) -> (u16, Value) {
    match req {
        Value::Dict(d) => match d.get("text") {
            Some(Value::Str(t)) if t.chars().count() <= PREVIEW_MAX => {
                let wiki: indexmap::IndexMap<String, String> = mdhtml::wiki_names(t)
                    .into_iter()
                    .take(PREVIEW_NAMES)
                    .filter_map(|name| {
                        // 폴더 경로 링크를 끝 조각으로 찾았으면 끝 이름을 열쇠로 넣어 노트 화면처럼 끝 이름이 보인다
                        // (제목이 이름 그대로일 때만 전체 이름)
                        let (title, href) = name_href(get, &name)?;
                        let key = if title == name { name } else { mdhtml::wiki_leaf(&name).unwrap_or(name) };
                        Some((key, href))
                    })
                    .collect();
                (200, Value::dict([("html", Value::Str(mdhtml::render(t, Some(&wiki), false, false, "")))]))
            }
            _ => (400, Value::dict([("error", Value::str("bad_request"))])),
        },
        _ => (400, Value::dict([("error", Value::str("bad_request"))])),
    }
}
