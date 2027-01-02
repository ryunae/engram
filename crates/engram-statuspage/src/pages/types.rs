//! 틀 화면(/types). 틀은 노트에 칸을 정해 둔 양식이다. 새 틀을 만들고, 있는 노트 틀에는 안전한 바꾸기만 한다:
//! 칸 더하기, 선택지 더하기, 보이는 이름 바꾸기, 본문 틀(새 항목 본문에 채울 글) 정하기. 폼 하나가 동작 하나이고 `edit.js` 가 `/types/act` 로 보낸다(`edits::types_act`).

use super::*;
use crate::edits::{TYPE_FORMATS, type_editable};

const KIND_NAMES: [(&str, &str); 4] = [("note", "노트"), ("task", "할 일"), ("event", "일정"), ("project", "프로젝트")];

fn format_name(f: &str) -> &str {
    TYPE_FORMATS.iter().find(|x| x.0 == f).map_or(f, |x| x.1)
}

fn act_form(op: &str, attrs: &str, inner: &str, button: &str) -> String {
    format!(r#"<form class="tact fields" data-op="{op}"{attrs}>{inner}<button class="save">{button}</button>{SAID}</form>"#)
}

fn prop_li(p: &Value, attrs: &str, editable: bool) -> R<String> {
    let name = str_of(get(p, "name")?);
    let label = get(p, "label")?;
    let shown = if truthy(label) { str_of(label) } else { name.clone() };
    let format = str_of(get(p, "format")?);
    let options: Vec<String> = match get(p, "options")? {
        Value::List(l) => l.iter().map(str_of).collect(),
        _ => Vec::new(),
    };
    let mut meta = vec![format_name(&format).to_owned()];
    if !options.is_empty() {
        meta.push(options.join(", "));
    }
    if get(p, "required").is_ok_and(truthy) {
        meta.push("필수".to_owned());
    }
    if get(p, "hidden").is_ok_and(truthy) {
        meta.push("숨김".to_owned());
    }
    let text = format!("<b>{}</b><small>{}</small>", e(&shown), e(&meta.join(" | ")));
    // 수정할 수 있는 칸은 줄 전체가 여닫는 단추다(따로 작은 단추를 두지 않는다)
    if editable {
        let attrs = format!(r#"{attrs} data-prop="{}""#, e(&name));
        let mut forms = act_form(
            "label",
            &attrs,
            &format!(
                r#"<label><span>보이는 이름</span><input name="label" value="{}" maxlength="40" required enterkeyhint="done"></label>"#,
                e(&shown)
            ),
            "이름 바꾸기",
        );
        // 선택지가 없는 고르기 칸은 무엇이든 받는다. 그런 칸에는 선택지를 더하지 않는다(더하면 그 하나만 받게 좁아진다)
        if matches!(format.as_str(), "select" | "multiselect") && !options.is_empty() {
            forms += &act_form(
                "option",
                &attrs,
                r#"<label><span>새 선택지</span><input name="option" maxlength="40" required enterkeyhint="done"></label>"#,
                "선택지 추가",
            );
        }
        return Ok(format!(r#"<li class="tedit"><details><summary><span>{text}</span></summary>{forms}</details></li>"#));
    }
    Ok(format!("<li><div>{text}</div></li>"))
}

fn type_card(t: &Value) -> R<String> {
    let name = str_of(at(t, "name")?);
    let kind = str_of(at(t, "kind")?);
    let kind_name = KIND_NAMES.iter().find(|k| k.0 == kind).map_or(kind.as_str(), |k| k.1);
    let editable = type_editable(t);
    let attrs = format!(r#" data-type="{}" data-version="{}""#, e(&name), e(&str_of(at(t, "version")?)));
    let props = items(at(t, "props")?)?;
    let (mut rows, mut n) = (String::new(), 0);
    for p in props.iter().filter(|p| matches!(p, Value::Dict(_)) && get(p, "name").is_ok_and(truthy)) {
        rows += &prop_li(p, &attrs, editable)?;
        n += 1;
    }
    // 폰(767px 이하)에서는 칸 목록을 「칸 N개」 스위치로 접어 둔다. 넓은 화면은 스위치를 숨기고 다 편다(page.css)
    let list = if rows.is_empty() {
        r#"<p class="m">아직 칸이 없어요</p>"#.to_owned()
    } else {
        format!(r#"<details class="moresw tfold"><summary>칸 {n}개</summary></details><ul class="irows tprops">{rows}</ul>"#)
    };
    let add = if editable {
        let formats: String = TYPE_FORMATS.iter().map(|(v, n)| format!(r#"<option value="{v}">{n}</option>"#)).collect();
        let inner = format!(
            r#"<label><span>칸 이름</span><input name="name" maxlength="40" required></label><label><span>종류</span><select name="format">{formats}</select></label><label><span>선택지(선택 종류일 때, 쉼표로 구분)</span><input name="options" maxlength="600" placeholder="예: 읽는 중, 다 읽음"></label><label class="tchk"><input type="checkbox" name="required"> 필수 칸</label>"#
        );
        // 본문 틀: 이 틀로 본문 없이 만든 항목에 채워진다. 옛 API 는 body 를 주지 않으니 없으면 빈 글로 본다
        let body = get(t, "body").map(str_of).unwrap_or_default();
        let body_form = act_form(
            "body",
            &attrs,
            &format!(
                "<label><span>새 항목에 넣을 본문({{{{date}}}} 날짜, {{{{weekday}}}} 요일, {{{{time}}}} 시각, {{{{title}}}} 제목)</span><textarea name=\"body\" rows=\"8\" maxlength=\"40000\">\n{}</textarea></label>",
                e(&body)
            ),
            "본문 양식 저장",
        );
        format!(
            r#"<details class="tmore"><summary>칸 추가</summary>{}</details><details class="tmore"><summary>본문 양식{}</summary>{body_form}</details>"#,
            act_form("prop", &attrs, &inner, "칸 추가"),
            if body.is_empty() { "" } else { " 있음" }
        )
    } else {
        String::new()
    };
    // 그 틀의 글에 DB 가 늘 붙이는 태그. 여기서 고치지는 않는다. 옛 API 는 tags 를 주지 않는다
    let tags = match get(t, "tags")? {
        Value::List(l) if !l.is_empty() => format!(" | 자동으로 붙는 태그 {}", l.iter().map(str_of).collect::<Vec<_>>().join(", ")),
        _ => String::new(),
    };
    Ok(format!(
        r#"<section class="card tframe"><h2>{}</h2><p class="m">{} 양식<span class="tn"> | 칸 {}개</span>{}</p>{list}{add}</section>"#,
        e(&name),
        e(kind_name),
        props.len(),
        e(&tags)
    ))
}

pub fn types_page(types: &Value) -> R<String> {
    let list = items(types)?;
    // 고칠 수 있는 노트 틀을 앞에 둔다
    let mut cards = String::new();
    for t in list.iter().filter(|t| type_editable(t)).chain(list.iter().filter(|t| !type_editable(t))) {
        cards += &type_card(t)?;
    }
    let new = act_form(
        "new",
        "",
        r#"<label><span>이름</span><input name="name" maxlength="40" required placeholder="예: 독서 기록"></label>"#,
        "양식 만들기",
    );
    Ok(page_head("양식", list.len()) + &format!(r#"<div class="sheet">{}{cards}</div>"#, card("tframe", "새 양식", "", &new)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_page_offers_only_safe_changes() {
        let types = json::loads(
            r#"[{"name": "고객", "kind": "project", "subkinds": ["client"], "statuses": [], "version": 2, "props": [{"name": "담당", "format": "text"}]},
                {"name": "루틴", "kind": "note", "subkinds": [], "statuses": [], "version": 1, "tags": [], "props": [{"name": "r1", "label": "물", "format": "select", "options": ["했음"]}]},
                {"name": "독<서>", "kind": "note", "subkinds": [], "statuses": [], "version": 3, "tags": ["민<감", "나"], "body": "{{title}}\n<b>{{date}}</b>", "props": [
                    {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중", "다 읽음"], "required": true},
                    {"name": "쪽", "format": "number"}, {"name": "아무", "format": "multiselect"}, {"name": "끝", "format": "check"}]}]"#,
        )
        .unwrap();
        let html = types_page(&types).unwrap();
        // 고칠 수 있는 틀이 앞이고, 이름은 글자로만 나간다
        let (book, client) = (html.find("독&lt;서&gt;").unwrap(), html.find("<h2>고객</h2>").unwrap());
        assert!(book < client && !html.contains("독<서>"), "{html}");
        assert!(html.contains(r#"<form class="tact fields" data-op="new">"#), "{html}");
        assert!(html.contains("<b>상태</b><small>선택 | 읽는 중, 다 읽음 | 필수</small>"), "{html}");
        assert!(html.contains("<b>끝</b><small>체크</small>") && html.contains("<b>쪽</b><small>숫자</small>"), "{html}");
        assert!(html.contains(r#"data-op="prop" data-type="독&lt;서&gt;" data-version="3""#), "{html}");
        assert!(html.contains(r#"data-op="label" data-type="독&lt;서&gt;" data-version="3" data-prop="state""#), "{html}");
        // 선택지 더하기는 선택지가 있는 고르기 칸에만, 고치는 폼은 고칠 수 있는 틀에만
        assert_eq!(html.matches(r#"data-op="option""#).count(), 1, "{html}");
        assert_eq!(html.matches(r#"data-op="prop""#).count(), 1, "{html}");
        assert_eq!(html.matches(r#"data-op="label""#).count(), 4, "{html}");
        // 수정할 수 있는 칸은 줄 전체가 여닫는 단추이고, 수정할 수 없는 양식의 칸은 글뿐이다
        assert_eq!(html.matches(r#"<li class="tedit"><details><summary><span><b>"#).count(), 4, "{html}");
        assert!(html.contains("<li><div><b>담당</b><small>글</small></div></li>"), "{html}");
        assert!(html.contains(r#"<option value="check">체크</option>"#) && !html.contains("지우기"), "{html}");
        // 본문 틀 폼은 고칠 수 있는 틀에만, 지금 글이 글자로만 들어간다
        assert_eq!(html.matches(r#"data-op="body""#).count(), 1, "{html}");
        assert!(
            html.contains(
                r#"<summary>본문 양식 있음</summary><form class="tact fields" data-op="body" data-type="독&lt;서&gt;" data-version="3">"#
            ),
            "{html}"
        );
        assert!(html.contains("maxlength=\"40000\">\n{{title}}\n&lt;b&gt;{{date}}&lt;/b&gt;</textarea>"), "{html}");
        // 늘 붙는 태그는 정해 둔 틀에만 보인다. 옛 API 처럼 tags 가 없어도 된다
        assert_eq!(html.matches("자동으로 붙는 태그").count(), 1, "{html}");
        assert!(
            html.contains(r#"<p class="m">노트 양식<span class="tn"> | 칸 4개</span> | 자동으로 붙는 태그 민&lt;감, 나</p>"#),
            "{html}"
        );
        // 폰에서 접는 스위치는 칸 목록 바로 앞에, 보이는 칸 수로
        assert!(html.contains(r#"<details class="moresw tfold"><summary>칸 4개</summary></details><ul class="irows tprops">"#), "{html}");
        assert_eq!(html.matches("tfold").count(), 3, "{html}");
    }
}
