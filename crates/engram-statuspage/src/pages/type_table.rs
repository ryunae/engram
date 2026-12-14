//! 틀 항목 표(/types/items?type=이름). 줄은 그 틀을 쓰는 항목, 칸은 틀의 속성이다.
//! 정렬과 거르기는 주소(`sort`, `desc`, `q`)로 하고 서버가 그린다. 칸은 그 자리에서 고친다(edit.js 의 tcell, /edit 의 cell).

use std::cmp::Ordering;

use engram_core::json::Value;
use engram_core::py::urlencode;

use super::{PAGE_ROWS, SAID, page_head_with};
use crate::v::{R, at, e, get, items, s_of, str_of};

/// API 가 한 번에 주는 줄 수(`GET /type/items` 의 limit 꼭대기).
pub const TYPE_ROWS_MAX: usize = 1000;

/// 주소의 `sort` 에서 제목 칸을 가리키는 말. 이름이 점 하나인 틀 칸이 있으면 그 칸으로는 정렬하지 못한다(제목으로 잰다).
pub(super) const TITLE: &str = ".";

/// 칸 값을 화면 글로. 여러 개 고르기는 쉼표로 잇고, 빈 값은 빈 글이다.
pub(super) fn shown(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::List(l)) => l.iter().map(str_of).collect::<Vec<_>>().join(", "),
        Some(Value::Bool(b)) => if *b { "예" } else { "" }.to_owned(),
        Some(v) => str_of(v),
    }
}

/// 빈 값은 늘 뒤로. 숫자 칸(`number`)만 숫자로 재고 나머지는 글자 차례로 잰다.
/// 값을 보고 쌍마다 숫자인지 정하면 "10" < "1a" < "2" < "10" 처럼 차례가 돌아 `sort_by` 가 패닉한다.
pub(super) fn order(a: &str, b: &str, number: bool, desc: bool) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    let num = |s: &str| s.parse::<f64>().ok().filter(|n| !n.is_nan());
    let by = match (num(a).filter(|_| number), num(b).filter(|_| number)) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        // 숫자 칸에 숫자 아닌 값이 남아 있으면 숫자 뒤에 글자 차례로 둔다
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.to_lowercase().cmp(&b.to_lowercase()),
    };
    if desc { by.reverse() } else { by }
}

pub(super) fn href(name: &str, q: &str, sort: &str, desc: bool, n: usize) -> String {
    let n = n.to_string();
    let mut pairs = vec![("type", name)];
    if !q.is_empty() {
        pairs.push(("q", q));
    }
    if !sort.is_empty() {
        pairs.push(("sort", sort));
    }
    if desc {
        pairs.push(("desc", "1"));
    }
    if n != PAGE_ROWS.to_string() {
        pairs.push(("n", &n));
    }
    format!("/types/items?{}", urlencode(&pairs))
}

/// 칸 하나의 입력. `label` 은 읽는 말(항목 제목과 칸 이름)이다. 연결 칸과 모르는 종류는 글로만 보인다.
pub(super) fn control(def: &Value, now: Option<&Value>, label: &str) -> R<String> {
    let (name, format) = (e(s_of(at(def, "name")?)?), s_of(at(def, "format")?)?);
    let text = shown(now);
    let common = format!(r#"name="{name}" data-f="{format}" data-was="{}" aria-label="{}""#, e(&text), e(label));
    let options: Vec<String> = match get(def, "options") {
        Ok(Value::List(l)) => l.iter().map(str_of).collect(),
        _ => Vec::new(),
    };
    Ok(match format {
        "check" => {
            let on = matches!(now, Some(Value::Bool(true)));
            format!(
                r#"<input type="checkbox" name="{name}" data-f="check" data-was="{on}" aria-label="{}"{}>"#,
                e(label),
                if on { " checked" } else { "" }
            )
        }
        "select" if !options.is_empty() => {
            let mut all = vec![String::new()];
            all.extend(options);
            if !all.contains(&text) {
                all.push(text.clone());
            }
            let opts: String = all
                .iter()
                .map(|o| format!(r#"<option value="{0}"{1}>{0}</option>"#, e(o), if *o == text { " selected" } else { "" }))
                .collect();
            format!("<select {common}>{opts}</select>")
        }
        "date" => format!(r#"<input type="date" {common} value="{}">"#, e(&text)),
        "number" => format!(r#"<input inputmode="decimal" {common} value="{}" maxlength="40">"#, e(&text)),
        "text" | "url" | "select" | "multiselect" => format!(r#"<input {common} value="{}" maxlength="200">"#, e(&text)),
        _ => e(&text),
    })
}

/// `data` 는 `GET /type/items`(없는 틀이면 `Null`), `types` 는 `GET /types`. `rows` 는 보일 줄 수다.
pub fn type_table(data: &Value, types: &Value, q: &str, sort: &str, desc: bool, rows: usize) -> R<String> {
    let name = match data {
        Value::Null => "",
        d => s_of(at(at(d, "type")?, "name")?)?,
    };
    let mut chips = String::new();
    for t in items(types)? {
        let n = s_of(at(t, "name")?)?;
        chips += &format!(
            r#"<a class="chip{}" href="{}">{}</a>"#,
            if n == name { " on" } else { "" },
            e(&href(n, "", "", false, PAGE_ROWS)),
            e(n)
        );
    }
    let picks = format!(r#"<p class="chips ttypes">{chips}</p>"#);
    if name.is_empty() {
        return Ok(format!(r#"{}{picks}<p class="m">틀을 고르면 그 틀을 쓰는 항목이 표로 나와요.</p>"#, page_head_with("틀 항목 표", "")));
    }
    let defs = items(at(at(data, "type")?, "props")?)?;
    let cell = |it: &Value, key: &str| -> String {
        if key == TITLE {
            return str_of(at(it, "title").unwrap_or(&Value::Null));
        }
        match get(it, "props") {
            Ok(Value::Dict(p)) => shown(p.get(key)),
            _ => String::new(),
        }
    };
    let keys: Vec<&str> = defs.iter().filter_map(|d| s_of(at(d, "name").ok()?).ok()).collect();
    let sort = if sort == TITLE || keys.contains(&sort) { sort } else { "" };
    let needle = q.to_lowercase();
    let mut list: Vec<&Value> = items(at(data, "items")?)?
        .iter()
        .filter(|it| {
            needle.is_empty() || std::iter::once(TITLE).chain(keys.iter().copied()).any(|k| cell(it, k).to_lowercase().contains(&needle))
        })
        .collect();
    // 정렬을 고르지 않으면 API 차례(최근 것부터) 그대로다
    if !sort.is_empty() {
        let number =
            defs.iter().any(|d| get(d, "name").is_ok_and(|n| str_of(n) == sort) && get(d, "format").is_ok_and(|f| str_of(f) == "number"));
        list.sort_by(|a, b| order(&cell(a, sort), &cell(b, sort), number, desc));
    }
    let total = str_of(at(data, "total")?);
    let fetched = items(at(data, "items")?)?.len();
    let mut head = String::new();
    for (key, label) in std::iter::once((TITLE, "제목".to_owned())).chain(defs.iter().filter_map(|d| {
        let n = s_of(at(d, "name").ok()?).ok()?;
        let l = match get(d, "label") {
            Ok(Value::Str(l)) if !l.is_empty() => l.clone(),
            _ => n.to_owned(),
        };
        Some((n, l))
    })) {
        let on = key == sort;
        // 정렬 표시(세모)는 CSS 가 aria-sort 를 보고 그린다
        let aria = match (on, desc) {
            (false, _) => "none",
            (true, false) => "ascending",
            (true, true) => "descending",
        };
        head += &format!(
            r#"<th scope="col" aria-sort="{aria}"><a href="{}">{}</a></th>"#,
            e(&href(name, q, key, on && !desc, rows)),
            e(&label)
        );
    }
    let mut body = String::new();
    for it in list.iter().take(rows) {
        let title = str_of(at(it, "title")?);
        let id = str_of(at(it, "id")?);
        let mut tds = format!(r#"<td data-th="제목"><a href="/item/{id}">{}</a></td>"#, e(&title));
        for d in defs {
            let key = s_of(at(d, "name")?)?;
            let label = match get(d, "label") {
                Ok(Value::Str(l)) if !l.is_empty() => l.as_str(),
                _ => key,
            };
            let now = match get(it, "props") {
                Ok(Value::Dict(p)) => p.get(key),
                _ => None,
            };
            tds += &format!(r#"<td data-th="{}">{}</td>"#, e(label), control(d, now, &format!("{title} {label}"))?);
        }
        body += &format!(r#"<tr data-id="{id}" data-version="{}">{tds}</tr>"#, str_of(at(it, "version")?));
    }
    let count = if needle.is_empty() { format!("{total}개") } else { format!("{total}개 가운데 {}개", list.len()) };
    let capped = if fetched >= TYPE_ROWS_MAX { format!(" 최근 {TYPE_ROWS_MAX}개 안에서 보여 줘요.") } else { String::new() };
    let more = if list.len() > rows {
        format!(
            r#"<p class="more"><a class="chip" href="{}">{PAGE_ROWS}개 더 보기</a> <span class="m">{}개 가운데 {rows}개</span></p>"#,
            e(&href(name, q, sort, desc, rows + PAGE_ROWS)),
            list.len()
        )
    } else {
        String::new()
    };
    let hidden: String = [("type", name), ("sort", sort), ("desc", if desc && !sort.is_empty() { "1" } else { "" })]
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!(r#"<input type="hidden" name="{k}" value="{}">"#, e(v)))
        .collect();
    let table = if list.is_empty() {
        format!(
            r#"<p class="m">{}</p>"#,
            if needle.is_empty() { "이 틀을 쓰는 항목이 아직 없어요." } else { "찾는 말에 맞는 항목이 없어요." }
        )
    } else {
        format!(r#"<div class="scroll"><table class="ttable"><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table></div>{more}"#)
    };
    Ok(format!(
        r#"{}{picks}<section class="tview"><form method="get" action="/types/items">{hidden}<input type="search" name="q" value="{}" maxlength="200" placeholder="이 표에서 찾기" aria-label="이 표에서 찾기"></form><p class="m">{count}.{capped} 칸을 고치면 바로 저장돼요.</p>{SAID}{table}</section>"#,
        page_head_with(name, ""),
        e(q)
    ))
}

#[cfg(test)]
mod tests {
    use engram_core::json;

    use super::*;

    fn data() -> Value {
        json::loads(
            r#"{"type": {"name": "독서", "kind": "note", "version": 1, "props": [
                 {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중", "다 읽음"]},
                 {"name": "쪽", "format": "number"}, {"name": "책", "format": "ref"}]},
               "total": 3, "items": [
                 {"id": 3, "title": "가 <책>", "version": 2, "props": {"state": "다 읽음", "쪽": 90}},
                 {"id": 2, "title": "나", "version": 1, "props": {"쪽": 1200, "책": 7}},
                 {"id": 1, "title": "다", "version": 5, "props": {}}]}"#,
        )
        .unwrap()
    }

    fn ids(html: &str) -> Vec<&str> {
        html.split(r#"<tr data-id=""#).skip(1).map(|s| s.split('"').next().unwrap()).collect()
    }

    #[test]
    fn sorts_filters_and_draws_controls() {
        let types = json::loads(r#"[{"name": "독서"}, {"name": "영화"}]"#).unwrap();
        let plain = type_table(&data(), &types, "", "", false, 50).unwrap();
        assert_eq!(ids(&plain), ["3", "2", "1"]);
        assert!(plain.contains(r#"<a class="chip on" href="/types/items?type=%EB%8F%85%EC%84%9C">독서</a>"#), "{plain}");
        assert!(
            plain.contains(r#"<tr data-id="3" data-version="2"><td data-th="제목"><a href="/item/3">가 &lt;책&gt;</a></td>"#),
            "{plain}"
        );
        assert!(plain.contains(r#"<option value="다 읽음" selected>"#) && plain.contains(r#"data-f="number" data-was="90""#), "{plain}");
        // 연결 칸은 글로만 보인다
        assert!(plain.contains(r#"<td data-th="책">7</td>"#), "{plain}");
        // 숫자 칸은 숫자로 재고, 빈 값은 어느 쪽 정렬에서도 뒤다
        assert_eq!(ids(&type_table(&data(), &types, "", "쪽", false, 50).unwrap()), ["3", "2", "1"]);
        assert_eq!(ids(&type_table(&data(), &types, "", "쪽", true, 50).unwrap()), ["2", "3", "1"]);
        assert_eq!(ids(&type_table(&data(), &types, "", ".", true, 50).unwrap()), ["1", "2", "3"]);
        // 정렬을 고르지 않으면 받은 차례 그대로고 어느 머리 칸에도 표시가 없다
        assert!(!plain.contains("ending"), "{plain}");
        assert!(type_table(&data(), &types, "", "쪽", true, 50).unwrap().contains(
            r#"<th scope="col" aria-sort="descending"><a href="/types/items?type=%EB%8F%85%EC%84%9C&amp;sort=%EC%AA%BD">쪽</a>"#
        ));
        let found = type_table(&data(), &types, "읽음", "", false, 50).unwrap();
        assert_eq!(ids(&found), ["3"]);
        assert!(found.contains("3개 가운데 1개"), "{found}");
        assert!(type_table(&data(), &types, "없는 말", "", false, 50).unwrap().contains("찾는 말에 맞는 항목이 없어요."));
        let cut = type_table(&data(), &types, "", "", false, 2).unwrap();
        assert_eq!(ids(&cut), ["3", "2"]);
        assert!(cut.contains("3개 가운데 2개"), "{cut}");
        assert!(type_table(&Value::Null, &types, "", "", false, 50).unwrap().contains("틀을 고르면"));
    }

    /// 글 칸에 숫자와 글자가 섞여도 차례가 돌지 않는다(값을 보고 숫자로 재면 "10" < "1a" < "2" < "10").
    #[test]
    fn mixed_text_values_sort_in_one_order() {
        let vals = ["10", "1a", "2", "", "9", "b", "02", "1e3", "NaN", "-1", "A", "10"];
        for number in [false, true] {
            for desc in [false, true] {
                for a in vals {
                    for b in vals {
                        assert_eq!(order(a, b, number, desc), order(b, a, number, desc).reverse(), "{a:?} {b:?}");
                        for c in vals {
                            if order(a, b, number, desc) != Ordering::Greater && order(b, c, number, desc) != Ordering::Greater {
                                assert_ne!(order(a, c, number, desc), Ordering::Greater, "{a:?} {b:?} {c:?} number={number} desc={desc}");
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(order("10", "2", false, false), Ordering::Less, "글 칸은 글자 차례");
        assert_eq!(order("10", "2", true, false), Ordering::Greater, "숫자 칸은 숫자 차례");
        // 표로도: 글 칸에 섞인 값을 많이 넣어 정렬해도 패닉하지 않고 글자 차례로 나온다
        let rows: Vec<String> = (0..60)
            .map(|i| format!(r#"{{"id": {i}, "title": "t", "version": 1, "props": {{"메모": "{}"}}}}"#, vals[i % vals.len()]))
            .collect();
        let d = json::loads(&format!(
            r#"{{"type": {{"name": "독서", "kind": "note", "version": 1, "props": [{{"name": "메모", "format": "text"}}]}}, "total": 60, "items": [{}]}}"#,
            rows.join(",")
        ))
        .unwrap();
        let html = type_table(&d, &json::loads("[]").unwrap(), "", "메모", false, 100).unwrap();
        let got: Vec<&str> = html.split(r#"data-f="text" data-was=""#).skip(1).map(|s| s.split('"').next().unwrap()).collect();
        let mut want: Vec<&str> = (0..60).map(|i| vals[i % vals.len()]).collect();
        want.sort_by_key(|v| (v.is_empty(), v.to_lowercase()));
        assert_eq!(got, want);
    }
}
