//! 노트 본문에 끼운 틀 항목 표(`> [!type] 틀 이름`). 본문에는 틀 이름과 고른 것만 남고 줄은 틀 항목이 정본이다.
//! mdhtml 이 낸 자리(`div.bx.bx-type`)를 항목 화면이 여기서 표로 바꾼다. 칸은 틀 항목 표와 같은 길(edit.js 의 tcell, /edit 의 cell)로 고친다.
//! 고르는 줄: `찾기: 말`, `정렬: 칸 이름`(뒤에 ` 내림` 을 붙이면 거꾸로), `칸: 이름, 이름`(보일 칸), `줄: 수`(1~50, 기본 10).

use engram_core::json::Value;

use engram_core::py::urlencode;

use super::SAID;
use super::type_table::{TITLE, control, order, shown};
use crate::v::{R, at, e, get, items, s_of, str_of};

/// 자리의 여는 태그 끝. 본문 글은 따옴표가 `&quot;` 로 나가므로 이 글은 mdhtml 의 `type_slot` 만 낸다(앞에 `data-l` 이 붙을 수 있다).
const OPEN: &str = "class=\"bx bx-type\">";
const NAME: &str = "<p class=\"co-t\">";
/// 한 화면에서 표로 바꾸는 자리 수. 자리마다 틀 항목을 읽는다(같은 틀은 한 번).
// ponytail: 넘는 자리는 이름만 보인다. 노트 하나에 표가 이보다 많이 필요해지면 읽기를 한꺼번에 하게 바꾼다
const SLOTS_MAX: usize = 8;
const ROWS: usize = 10;
const ROWS_MAX: usize = 50;

#[derive(Debug, Default, PartialEq)]
struct Slot {
    name: String,
    q: String,
    sort: String,
    desc: bool,
    cols: Vec<String>,
    rows: usize,
}

/// `v::e` 를 되돌린다. 자리 안의 글은 `e` 로만 나온다.
fn plain(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#x27;", "'").replace("&amp;", "&")
}

/// 자리 안쪽(`<p class="co-t">이름</p><p>줄</p>...`)을 읽는다. 그 꼴이 아니면(제목 없는 `[!type]` 상자) `None`.
fn slot(inner: &str) -> Option<Slot> {
    let (name, mut rest) = inner.strip_prefix(NAME)?.split_once("</p>")?;
    let mut s = Slot { name: plain(name), rows: ROWS, ..Slot::default() };
    while let Some((line, after)) = rest.strip_prefix("<p>").and_then(|r| r.split_once("</p>")) {
        rest = after;
        let line = plain(line);
        let Some((key, val)) = line.split_once(':') else { continue };
        let val = val.trim();
        match key.trim() {
            "찾기" => s.q = val.to_owned(),
            "정렬" => {
                let up = val.strip_suffix("내림").map(str::trim_end);
                s.desc = up.is_some();
                s.sort = up.unwrap_or(val).to_owned();
            }
            "칸" => s.cols = val.split(',').map(|c| c.trim().to_owned()).filter(|c| !c.is_empty()).collect(),
            "줄" => s.rows = val.parse::<usize>().map_or(ROWS, |n| n.clamp(1, ROWS_MAX)),
            _ => {}
        }
    }
    (rest.is_empty() && !s.name.is_empty()).then_some(s)
}

fn label(d: &Value) -> &str {
    match (get(d, "label"), get(d, "name")) {
        (Ok(Value::Str(l)), _) if !l.is_empty() => l,
        (_, Ok(Value::Str(n))) => n,
        _ => "",
    }
}

/// 자리 하나의 안쪽. `data` 는 `GET /type/items`(없는 틀이면 `Null`).
fn embed(data: &Value, s: &Slot) -> R<String> {
    if matches!(data, Value::Null) {
        return Ok(format!(r#"{NAME}{}</p><p class="m">이 이름의 틀을 찾지 못했어요.</p>"#, e(&s.name)));
    }
    let name = s_of(at(at(data, "type")?, "name")?)?;
    let all = items(at(at(data, "type")?, "props")?)?;
    // 칸은 이름이나 보이는 이름으로 고른다
    let named = |want: &str| all.iter().find(|d| label(d) == want || get(d, "name").is_ok_and(|n| str_of(n) == want));
    let mut defs: Vec<&Value> = if s.cols.is_empty() { all.iter().collect() } else { s.cols.iter().filter_map(|c| named(c)).collect() };
    // 같은 칸을 두 번 적어도(이름과 보이는 이름으로 한 번씩 포함) 한 번만 보인다
    let mut seen: Vec<*const Value> = Vec::new();
    defs.retain(|d| {
        !seen.contains(&std::ptr::from_ref(*d)) && {
            seen.push(std::ptr::from_ref(*d));
            true
        }
    });
    let sort = match s.sort.as_str() {
        "" => "",
        "제목" => TITLE,
        want => named(want).and_then(|d| s_of(at(d, "name").ok()?).ok()).unwrap_or(""),
    };
    let cell = |it: &Value, key: &str| -> String {
        if key == TITLE {
            return str_of(at(it, "title").unwrap_or(&Value::Null));
        }
        match get(it, "props") {
            Ok(Value::Dict(p)) => shown(p.get(key)),
            _ => String::new(),
        }
    };
    let keys: Vec<&str> = all.iter().filter_map(|d| s_of(at(d, "name").ok()?).ok()).collect();
    let needle = s.q.to_lowercase();
    let mut list: Vec<&Value> = items(at(data, "items")?)?
        .iter()
        .filter(|it| {
            needle.is_empty() || std::iter::once(TITLE).chain(keys.iter().copied()).any(|k| cell(it, k).to_lowercase().contains(&needle))
        })
        .collect();
    if !sort.is_empty() {
        // 제목으로 잴 때는 이름이 「제목」인 숫자 칸이 있어도 글자 차례다
        let number = sort != TITLE && named(&s.sort).is_some_and(|d| get(d, "format").is_ok_and(|f| str_of(f) == "number"));
        list.sort_by(|a, b| order(&cell(a, sort), &cell(b, sort), number, s.desc));
    }
    // 틀 항목 표(/types/items)의 주소 말(`type`, `q`, `sort`, `desc`)과 같다
    let desc = if s.desc { "1" } else { "" };
    let pairs: Vec<(&str, &str)> = [("type", name), ("q", s.q.as_str()), ("sort", sort), ("desc", desc)]
        .into_iter()
        .filter(|(k, v)| !v.is_empty() && (*k != "desc" || !sort.is_empty()))
        .collect();
    let full = e(&format!("/types/items?{}", urlencode(&pairs)));
    let head = format!(r#"{NAME}<a href="{full}">{}</a> <span>{}</span></p>"#, e(name), list.len());
    if list.is_empty() {
        let none =
            if needle.is_empty() { "이 틀을 쓰는 항목이 아직 없어요." } else { "찾는 말에 맞는 항목이 없어요." };
        return Ok(format!(r#"{head}<p class="m">{none}</p>"#));
    }
    let ths: String =
        std::iter::once("제목").chain(defs.iter().map(|d| label(d))).map(|l| format!(r#"<th scope="col">{}</th>"#, e(l))).collect();
    let mut body = String::new();
    for it in list.iter().take(s.rows) {
        let (title, id) = (str_of(at(it, "title")?), str_of(at(it, "id")?));
        let mut tds = format!(r#"<td data-th="제목"><a href="/item/{id}">{}</a></td>"#, e(&title));
        for d in &defs {
            let now = match get(it, "props") {
                Ok(Value::Dict(p)) => p.get(s_of(at(d, "name")?)?),
                _ => None,
            };
            // 노트 본문 폼 안이라 칸에 name 을 주지 않는다(폼의 title, day 같은 칸과 섞인다). edit.js 가 data-n 을 읽는다
            let input = control(d, now, &format!("{title} {}", label(d)))?.replacen(" name=\"", " data-n=\"", 1);
            tds += &format!(r#"<td data-th="{}">{input}</td>"#, e(label(d)));
        }
        body += &format!(r#"<tr data-id="{id}" data-version="{}">{tds}</tr>"#, str_of(at(it, "version")?));
    }
    let more = if list.len() > s.rows {
        format!(r#"<p class="m">{}개 가운데 {}개예요. <a href="{full}">표 전체 보기</a></p>"#, list.len(), s.rows)
    } else {
        String::new()
    };
    Ok(format!(
        r#"{head}<section class="tview">{SAID}<div class="scroll"><table class="ttable"><thead><tr>{ths}</tr></thead><tbody>{body}</tbody></table></div></section>{more}"#
    ))
}

/// 그린 본문의 틀 표 자리를 표로 바꾼다. `read` 는 틀 이름으로 `GET /type/items` 를 읽는다(없는 틀이면 `Null`).
pub fn fill_type_slots(html: &str, mut read: impl FnMut(&str) -> R<Value>) -> R<String> {
    let (mut out, mut rest, mut filled) = (String::with_capacity(html.len()), html, 0);
    let mut got: Vec<(String, Value)> = Vec::new();
    while let Some(at) = rest.find(OPEN) {
        let (before, after) = rest.split_at(at + OPEN.len());
        out += before;
        let Some(end) = after.find("</div>") else {
            rest = after;
            break;
        };
        let inner = &after[..end];
        rest = &after[end..];
        match slot(inner).filter(|_| filled < SLOTS_MAX) {
            Some(s) => {
                filled += 1;
                if !got.iter().any(|(n, _)| *n == s.name) {
                    got.push((s.name.clone(), read(&s.name)?));
                }
                let data = &got.iter().find(|(n, _)| *n == s.name).expect("방금 넣었다").1;
                out += &embed(data, &s)?;
            }
            None => out += inner,
        }
    }
    Ok(out + rest)
}

#[cfg(test)]
mod tests {
    use engram_core::json;

    use super::*;
    use crate::mdhtml;

    fn data() -> Value {
        json::loads(
            r#"{"type": {"name": "독서", "kind": "note", "version": 1, "props": [
                 {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중", "다 읽음"]},
                 {"name": "쪽", "format": "number"}, {"name": "책", "format": "ref"}]},
               "total": 3, "items": [
                 {"id": 3, "title": "가 <책>", "version": 2, "props": {"state": "다 읽음", "쪽": 90}},
                 {"id": 2, "title": "나", "version": 1, "props": {"state": "읽는 중", "쪽": 1200, "책": 7}},
                 {"id": 1, "title": "다", "version": 5, "props": {}}]}"#,
        )
        .unwrap()
    }

    fn ids(html: &str) -> Vec<&str> {
        html.split(r#"<tr data-id=""#).skip(1).map(|s| s.split('"').next().unwrap()).collect()
    }

    fn page(md: &str, live: bool) -> (String, Vec<String>) {
        let drawn = if live { mdhtml::render_live(md, None) } else { mdhtml::render(md, None, false, false, "") };
        let mut asked = Vec::new();
        let out = fill_type_slots(&drawn, |name| {
            asked.push(name.to_owned());
            Ok(if name == "독서" { data() } else { Value::Null })
        })
        .unwrap();
        (out, asked)
    }

    #[test]
    fn slot_in_a_note_becomes_the_type_table() {
        for live in [false, true] {
            let (out, asked) = page("앞 글\n\n> [!type] 독서\n\n뒷 글", live);
            assert_eq!(asked, ["독서"]);
            assert_eq!(ids(&out), ["3", "2", "1"], "{out}");
            assert!(
                out.contains(r#"<a href="/types/items?type=%EB%8F%85%EC%84%9C">독서</a> <span>3</span></p><section class="tview">"#),
                "{out}"
            );
            assert!(out.contains(r#"<td data-th="제목"><a href="/item/3">가 &lt;책&gt;</a></td>"#), "{out}");
            // 칸은 name 없이 data-n 으로 나간다(노트 본문 폼의 칸과 섞이지 않게)
            assert!(out.contains(r#"<select data-n="state" data-f="select""#) && !out.contains(" name=\""), "{out}");
            assert!(
                out.contains("앞 글") && out.contains("뒷 글") && out.matches("<div").count() == out.matches("</div>").count(),
                "{out}"
            );
            assert_eq!(out.contains(r#"<div data-l="2" class="bx bx-type">"#), live, "고치는 본문은 자리에 원문 줄이 남는다: {out}");
        }
    }

    #[test]
    fn options_filter_sort_pick_columns_and_cut_rows() {
        let (out, _) = page("> [!type] 독서\n> 정렬: 쪽 내림\n> 칸: 쪽\n> 줄: 2", false);
        assert_eq!(ids(&out), ["2", "3"], "{out}");
        assert!(out.contains(r#"<th scope="col">제목</th><th scope="col">쪽</th></tr>"#), "{out}");
        assert!(
            out.contains(
                r#"3개 가운데 2개예요. <a href="/types/items?type=%EB%8F%85%EC%84%9C&amp;sort=%EC%AA%BD&amp;desc=1">표 전체 보기</a>"#
            ),
            "{out}"
        );
        // 보이는 이름으로도 고르고, 찾기는 숨긴 칸의 값도 본다
        let (out, _) = page("> [!type] 독서\n> 찾기: 읽는 중\n> 칸: 쪽\n> 정렬: 상태", false);
        assert_eq!(ids(&out), ["2"], "{out}");
        assert_eq!(ids(&page("> [!type] 독서\n> 정렬: 제목 내림", false).0), ["1", "2", "3"]);
        assert!(page("> [!type] 독서\n> 찾기: 없는 말", false).0.contains("찾는 말에 맞는 항목이 없어요."));
        // 같은 칸을 두 번 적으면(이름, 보이는 이름) 한 번만 나온다
        let (out, _) = page("> [!type] 독서\n> 칸: 쪽, 상태, state, 쪽", false);
        assert!(out.contains(r#"<th scope="col">제목</th><th scope="col">쪽</th><th scope="col">상태</th></tr>"#), "{out}");
        // 이름이 「제목」인 숫자 칸이 있어도 「정렬: 제목」은 항목 제목을 글자 차례로 잰다
        let d = json::loads(
            r#"{"type": {"name": "독서", "kind": "note", "version": 1, "props": [{"name": "제목", "format": "number"}]},
               "total": 2, "items": [{"id": 1, "title": "10", "version": 1, "props": {}}, {"id": 2, "title": "9", "version": 1, "props": {}}]}"#,
        )
        .unwrap();
        let s = Slot { name: "독서".to_owned(), sort: "제목".to_owned(), rows: ROWS, ..Slot::default() };
        assert_eq!(ids(&embed(&d, &s).unwrap()), ["1", "2"]);
        // 모르는 줄과 없는 칸 이름은 넘어간다
        assert_eq!(ids(&page("> [!type] 독서\n> 아무 말\n> 정렬: 없는 칸\n> 줄: 많이", false).0), ["3", "2", "1"]);
    }

    #[test]
    fn unknown_type_and_plain_boxes_stay_text() {
        let (out, asked) = page("> [!type] 없는 <틀>\n\n> [!type]\n> 이름 없는 상자\n\n> [!type] 독서\n\n> [!type] 독서\n> 줄: 1", false);
        assert_eq!(asked, ["없는 <틀>", "독서"], "같은 틀은 한 번만 읽는다");
        assert!(out.contains(r#"<p class="co-t">없는 &lt;틀&gt;</p><p class="m">이 이름의 틀을 찾지 못했어요.</p></div>"#), "{out}");
        assert!(out.contains(r#"<div class="bx bx-type"><p>이름 없는 상자</p></div>"#), "{out}");
        assert_eq!(ids(&out), ["3", "2", "1", "3"], "{out}");
        // 본문에 자리 글을 그대로 적어도 자리가 되지 않는다
        let (out, asked) = page(r#"<div class="bx bx-type"><p class="co-t">독서</p></div>"#, false);
        assert!(asked.is_empty() && !out.contains("<table"), "{out}");
        // 자리가 많으면 앞의 여덟만 표가 된다
        let many = "> [!type] 독서\n> 줄: 1\n\n".repeat(SLOTS_MAX + 1);
        let (out, _) = page(&many, false);
        assert_eq!(out.matches("<table").count(), SLOTS_MAX, "{out}");
        assert!(out.ends_with(r#"<div class="bx bx-type"><p class="co-t">독서</p><p>줄: 1</p></div>"#), "{out}");
    }
}
