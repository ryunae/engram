//! 틀 화면(/types)의 동작: `POST /types/act`. 문(머리글·본문 종류·주인 기기)은 `http.rs` 가 `edit` 과 같은 차례로 본다.
//!
//! 동작은 넷이고 모두 안전한 바꾸기다. `new`(새 노트 틀), `prop`(칸 더하기), `option`(선택지 더하기), `label`(보이는 이름 바꾸기).
//! 본문 틀(`body`)은 틀 정의가 아니라 따로 간다(`type_body_act`, `POST /type/body`).
//! 칸 지우기와 종류 바꾸기는 없다(값까지 바꾸는 변환이 필요해서 API 도 거절한다). 화면은 바꿀 것만 보내고,
//! 손잡이가 지금 틀을 읽어 새 정의를 만든 뒤 `PUT /type` 에 판 번호와 함께 보낸다. 틀을 쓰는 항목과 어긋나면 API 가 통째로 거절한다.

use super::*;

/// 칸 종류와 화면에 보이는 이름. `core.put_type` 이 받는 종류와 같다.
pub const TYPE_FORMATS: [(&str, &str); 8] = [
    ("text", "글"),
    ("date", "날짜"),
    ("number", "숫자"),
    ("select", "고르기"),
    ("multiselect", "여러 개 고르기"),
    ("url", "주소"),
    ("ref", "연결"),
    ("check", "체크"),
];
/// 틀·칸·선택지 이름의 글자 수.
const NAME_MAX: usize = 40;
const OPTIONS_MAX: usize = 30;

/// 화면에서 고치는 틀인가. 노트 틀만이고, 루틴과 원고 글은 그 화면이 따로 다룬다.
pub fn type_editable(t: &Value) -> bool {
    let name = get(t, "name").ok();
    get(t, "kind").is_ok_and(|k| is(k, "note")) && !name.is_some_and(|n| is(n, ROUTINE) || is(n, MS_TYPE))
}

/// 앞뒤 공백을 뗀 1~40자 이름. 보이지 않는 글자뿐이거나 줄 바꿈이 있으면 거절.
fn name_of(d: &IndexMap<String, Value>, k: &str) -> Result<String, Refused> {
    match d.get(k) {
        Some(Value::Str(s)) => {
            let s = s.trim();
            if visible(s) && chars(s) <= NAME_MAX && !s.chars().any(char::is_control) { Ok(nfc(s)) } else { Err(Refused::bad(k)) }
        }
        _ => Err(Refused::bad(k)),
    }
}

fn only(d: &IndexMap<String, Value>, keys: &[&str]) -> Result<(), Refused> {
    match d.keys().find(|k| k.as_str() != "op" && !keys.contains(&k.as_str())) {
        Some(k) => Err(Refused::bad(k)),
        None => Ok(()),
    }
}

fn options_of(d: &IndexMap<String, Value>) -> Result<Vec<Value>, Refused> {
    let Some(Value::List(list)) = d.get("options") else { return Ok(Vec::new()) };
    let mut out: Vec<Value> = Vec::new();
    for o in list {
        let one: IndexMap<String, Value> = [("options".to_owned(), o.clone())].into_iter().collect();
        let name = Value::Str(name_of(&one, "options")?);
        if !out.iter().any(|x| same(x, &name)) {
            out.push(name);
        }
    }
    if out.len() > OPTIONS_MAX { Err(Refused::bad("options")) } else { Ok(out) }
}

/// 칸의 보이는 이름(label, 없으면 name).
fn shown(p: &Value) -> String {
    match get(p, "label") {
        Ok(l) if truthy(l) => str_of(l),
        _ => get(p, "name").map(str_of).unwrap_or_default(),
    }
}

/// 틀 항목 표의 「이 보기를 기본으로」(`op: view`). 틀 정의는 건드리지 않고 `POST /type/view` 로 보기 말과 묶는 칸·날짜 칸만 보낸다.
/// 틀 화면에서 못 고치는 틀(루틴, 프로젝트 틀)도 보기는 정할 수 있다. 없는 틀과 모르는 보기는 API 가 거절한다.
pub fn type_view_act(raw: &Value, owner: &str, post: &dyn Fn(&Value) -> R<Value>) -> E<Value> {
    let Value::Dict(d) = raw else { return Err(Refused::bad("body").into()) };
    only(d, &["type", "view", "by"])?;
    let word = |k: &str, max: usize| match d.get(k) {
        Some(Value::Str(s)) if chars(s) <= max => Ok(Value::str(s)),
        _ => Err(Refused::bad(k)),
    };
    post(&Value::dict([
        ("actor", Value::str(owner)),
        ("name", word("type", 200)?),
        ("view", word("view", 10)?),
        ("by", word("by", 200)?),
    ]))?;
    Ok(Value::dict([("ok", Value::Bool(true))]))
}

/// 틀 화면의 「본문 틀」(`op: body`). 그 틀로 본문 없이 만든 항목에 채워질 글이다. 빈 글이면 뗀다.
/// 틀 정의는 건드리지 않고 `POST /type/body` 로 보낸다. 화면에서 고치는 노트 틀만 받는다(판 번호는 화면이 같이 보내지만 쓰지 않는다).
pub fn type_body_act(raw: &Value, owner: &str, post: &dyn Fn(&Value) -> R<Value>, read: &dyn Fn() -> R<Value>) -> E<Value> {
    let Value::Dict(d) = raw else { return Err(Refused::bad("body").into()) };
    only(d, &["type", "version", "body"])?;
    let Some(Value::Str(type_name)) = d.get("type") else { return Err(Refused::bad("type").into()) };
    let body = match d.get("body") {
        Some(Value::Str(s)) if chars(s) <= NOTE_MAX => Value::str(s),
        _ => return Err(Refused::bad("body").into()),
    };
    if !items(&read()?)?.iter().any(|t| get(t, "name").is_ok_and(|n| is(n, type_name)) && type_editable(t)) {
        return Err(Refused::bad("type").into());
    }
    post(&Value::dict([("actor", Value::str(owner)), ("name", Value::str(type_name)), ("body", body)]))?;
    Ok(Value::dict([("ok", Value::Bool(true))]))
}

pub fn types_act(raw: &Value, owner: &str, put: &dyn Fn(&Value) -> R<Value>, read: &dyn Fn() -> R<Value>) -> E<Value> {
    let Value::Dict(d) = raw else { return Err(Refused::bad("body").into()) };
    let Some(Value::Str(op)) = d.get("op") else { return Err(Refused::bad("op").into()) };
    let done = |out: Value| -> E<Value> {
        Ok(Value::dict([("ok", Value::Bool(true)), ("name", at(&out, "name")?.clone()), ("version", at(&out, "version")?.clone())]))
    };
    if op == "new" {
        only(d, &["name"])?;
        let name = name_of(d, "name")?;
        // 같은 이름의 틀이 있으면 그 틀을 덮지 않는다
        if items(&read()?)?.iter().any(|t| get(t, "name").is_ok_and(|n| is(n, &name))) || name == ROUTINE || name == MS_TYPE {
            return Err(Refused::bad("name").into());
        }
        let body = Value::dict([
            ("actor", Value::str(owner)),
            ("name", Value::Str(name)),
            ("kind", Value::str("note")),
            ("props", Value::List(Vec::new())),
        ]);
        return done(put(&body)?);
    }
    let keys: &[&str] = match op.as_str() {
        "prop" => &["type", "version", "name", "format", "options", "required"],
        "option" => &["type", "version", "prop", "option"],
        "label" => &["type", "version", "prop", "label"],
        _ => return Err(Refused::bad("op").into()),
    };
    only(d, keys)?;
    let Some(Value::Str(type_name)) = d.get("type") else { return Err(Refused::bad("type").into()) };
    let version = match d.get("version") {
        Some(Value::Int(n)) if !n.is_empty() && n.len() <= 9 && n.bytes().all(|b| b.is_ascii_digit()) => Value::Int(n.clone()),
        _ => return Err(Refused::bad("version").into()),
    };
    let types = read()?;
    let Some(t) = items(&types)?.iter().find(|t| get(t, "name").is_ok_and(|n| is(n, type_name)) && type_editable(t)) else {
        return Err(Refused::bad("type").into());
    };
    let mut props = items(at(t, "props")?)?.to_vec();
    if op == "prop" {
        let name = name_of(d, "name")?;
        let format = match d.get("format") {
            Some(Value::Str(f)) if TYPE_FORMATS.iter().any(|x| x.0 == f) => f.clone(),
            _ => return Err(Refused::bad("format").into()),
        };
        // 이름이나 보이는 이름이 같은 칸이 있으면 화면에서 둘을 가릴 수 없다
        if props.iter().any(|p| get(p, "name").is_ok_and(|n| is(n, &name)) || shown(p) == name) {
            return Err(Refused::bad("name").into());
        }
        let picks = format == "select" || format == "multiselect";
        let options = options_of(d)?;
        // 고르는 칸은 선택지가 있어야 하고, 다른 칸은 선택지를 받지 않는다
        if picks == options.is_empty() {
            return Err(Refused::bad("options").into());
        }
        let required = match d.get("required") {
            None | Some(Value::Bool(false)) => false,
            Some(Value::Bool(true)) => true,
            Some(_) => return Err(Refused::bad("required").into()),
        };
        let mut p = IndexMap::new();
        p.insert("name".to_owned(), Value::Str(name));
        p.insert("format".to_owned(), Value::Str(format));
        if !options.is_empty() {
            p.insert("options".to_owned(), Value::List(options));
        }
        if required {
            p.insert("required".to_owned(), Value::Bool(true));
        }
        props.push(Value::Dict(p));
    } else {
        let Some(Value::Str(prop)) = d.get("prop") else { return Err(Refused::bad("prop").into()) };
        let Some(at_i) = props.iter().position(|p| get(p, "name").is_ok_and(|n| is(n, prop))) else {
            return Err(Refused::bad("prop").into());
        };
        if op == "label" {
            let label = name_of(d, "label")?;
            if props.iter().enumerate().any(|(i, p)| i != at_i && (get(p, "name").is_ok_and(|n| is(n, &label)) || shown(p) == label)) {
                return Err(Refused::bad("label").into());
            }
            if let Value::Dict(m) = &mut props[at_i] {
                m.insert("label".to_owned(), Value::Str(label));
            }
        } else {
            let option = Value::Str(name_of(d, "option")?);
            let Value::Dict(m) = &mut props[at_i] else { return Err(Refused::bad("prop").into()) };
            if !matches!(m.get("format"), Some(Value::Str(f)) if f == "select" || f == "multiselect") {
                return Err(Refused::bad("prop").into());
            }
            let mut list = match m.get("options") {
                Some(Value::List(l)) => l.clone(),
                _ => Vec::new(),
            };
            // 선택지가 없는 고르기 칸은 무엇이든 받는다. 하나를 더하면 그 하나만 받게 좁아지니 더하지 않는다
            if list.is_empty() || list.len() >= OPTIONS_MAX || list.iter().any(|x| same(x, &option)) {
                return Err(Refused::bad("option").into());
            }
            list.push(option);
            m.insert("options".to_owned(), Value::List(list));
        }
    }
    let body = Value::dict([
        ("actor", Value::str(owner)),
        ("name", Value::str(type_name)),
        ("kind", Value::str("note")),
        ("subkinds", at(t, "subkinds")?.clone()),
        ("statuses", at(t, "statuses")?.clone()),
        ("props", Value::List(props)),
        ("expected_version", version),
    ]);
    done(put(&body)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn j(s: &str) -> Value {
        json::loads(s).unwrap()
    }

    const TYPES: &str = r#"[
        {"name": "독서", "kind": "note", "subkinds": [], "statuses": [], "version": 3, "props": [
            {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중"]},
            {"name": "쪽", "format": "number"}, {"name": "아무", "format": "select"}]},
        {"name": "루틴", "kind": "note", "subkinds": [], "statuses": [], "version": 1, "props": []},
        {"name": "원고 글", "kind": "note", "subkinds": [], "statuses": [], "version": 1, "props": []},
        {"name": "고객", "kind": "project", "subkinds": ["client"], "statuses": [], "version": 2, "props": []}]"#;

    #[test]
    fn type_view_act_sends_view_and_by_only() {
        let sent = RefCell::new(Vec::new());
        let post = |b: &Value| {
            sent.borrow_mut().push(json::dumps(b, false, false));
            Ok(Value::Null)
        };
        let act = |s: &str| type_view_act(&j(s), "user", &post).map(|v| json::dumps(&v, false, false));
        assert_eq!(act(r#"{"op": "view", "type": "독서", "view": "board", "by": "state"}"#).ok(), Some(r#"{"ok": true}"#.to_owned()));
        assert_eq!(*sent.borrow(), [r#"{"actor": "user", "name": "독서", "view": "board", "by": "state"}"#]);
        for bad in [
            r#"{"op": "view", "type": "독서", "view": "board"}"#,
            r#"{"op": "view", "type": "독서", "view": "board", "by": "", "version": 1}"#,
            r#"{"op": "view", "type": 1, "view": "", "by": ""}"#,
        ] {
            assert!(act(bad).is_err(), "{bad}");
        }
        assert_eq!(sent.borrow().len(), 1);
    }

    #[test]
    fn type_body_act_sends_body_for_editable_note_types_only() {
        let sent = RefCell::new(Vec::new());
        let post = |b: &Value| {
            sent.borrow_mut().push(json::dumps(b, false, false));
            Ok(Value::Null)
        };
        let read = || Ok(j(TYPES));
        let act = |s: &str| type_body_act(&j(s), "user", &post, &read).map(|v| json::dumps(&v, false, false));
        let ok = Some(r#"{"ok": true}"#.to_owned());
        assert_eq!(act(r##"{"op": "body", "type": "독서", "version": 3, "body": "# {{title}}\n{{date}}"}"##).ok(), ok);
        assert_eq!(act(r#"{"op": "body", "type": "독서", "body": ""}"#).ok(), ok, "빈 글은 본문 틀을 뗀다");
        assert_eq!(
            *sent.borrow(),
            [r##"{"actor": "user", "name": "독서", "body": "# {{title}}\n{{date}}"}"##, r#"{"actor": "user", "name": "독서", "body": ""}"#]
        );
        let long = format!(r#"{{"op": "body", "type": "독서", "body": "{}"}}"#, "가".repeat(NOTE_MAX + 1));
        for bad in [
            r#"{"op": "body", "type": "독서"}"#,
            r#"{"op": "body", "type": "독서", "body": 1}"#,
            r#"{"op": "body", "type": "독서", "body": "x", "name": "y"}"#,
            r#"{"op": "body", "type": "루틴", "body": "x"}"#,
            r#"{"op": "body", "type": "원고 글", "body": "x"}"#,
            r#"{"op": "body", "type": "고객", "body": "x"}"#,
            r#"{"op": "body", "type": "없는 틀", "body": "x"}"#,
            long.as_str(),
        ] {
            assert!(act(bad).is_err(), "{}", &bad[..bad.len().min(80)]);
        }
        assert_eq!(sent.borrow().len(), 2);
    }

    #[test]
    fn types_act_sends_only_safe_changes() {
        let sent = RefCell::new(Vec::new());
        let put = |b: &Value| {
            sent.borrow_mut().push(json::dumps(b, false, false));
            Ok(j(r#"{"name": "독서", "version": 4}"#))
        };
        let read = || Ok(j(TYPES));
        let act = |s: &str| types_act(&j(s), "user", &put, &read);
        let ok = |s: &str| act(s).map(|v| json::dumps(&v, false, false)).unwrap_or_else(|_| panic!("{s}"));
        let refused = |s: &str| match act(s) {
            Err(Fail::Refused(r)) => r.field.unwrap_or_default(),
            _ => "passed".to_owned(),
        };
        assert_eq!(ok(r#"{"op": "new", "name": "  여행 "}"#), r#"{"ok": true, "name": "독서", "version": 4}"#);
        ok(
            r#"{"op": "prop", "type": "독서", "version": 3, "name": "별점", "format": "select", "options": ["1", "2", "1"], "required": true}"#,
        );
        ok(r#"{"op": "prop", "type": "독서", "version": 3, "name": "다 읽음", "format": "check"}"#);
        ok(r#"{"op": "option", "type": "독서", "version": 3, "prop": "state", "option": "다 읽음"}"#);
        ok(r#"{"op": "label", "type": "독서", "version": 3, "prop": "쪽", "label": "쪽수"}"#);
        let head = r#"{"actor": "user", "name": "독서", "kind": "note", "subkinds": [], "statuses": [], "props": [{"name": "state", "label": "상태", "format": "select", "options": ["읽는 중"#;
        let tail = r#"{"name": "아무", "format": "select"}"#;
        assert_eq!(
            *sent.borrow(),
            vec![
                r#"{"actor": "user", "name": "여행", "kind": "note", "props": []}"#.to_owned(),
                format!(
                    r#"{head}"]}}, {{"name": "쪽", "format": "number"}}, {tail}, {{"name": "별점", "format": "select", "options": ["1", "2"], "required": true}}], "expected_version": 3}}"#
                ),
                format!(
                    r#"{head}"]}}, {{"name": "쪽", "format": "number"}}, {tail}, {{"name": "다 읽음", "format": "check"}}], "expected_version": 3}}"#
                ),
                format!(r#"{head}", "다 읽음"]}}, {{"name": "쪽", "format": "number"}}, {tail}], "expected_version": 3}}"#),
                format!(r#"{head}"]}}, {{"name": "쪽", "format": "number", "label": "쪽수"}}, {tail}], "expected_version": 3}}"#),
            ]
        );
        // 있는 이름, 고칠 수 없는 틀, 겹치는 칸, 맞지 않는 선택지
        assert_eq!(refused(r#"{"op": "new", "name": "독서"}"#), "name");
        assert_eq!(refused(r#"{"op": "new", "name": " "}"#), "name");
        assert_eq!(refused(r#"{"op": "new", "name": "여행", "kind": "task"}"#), "kind");
        for t in ["루틴", "원고 글", "고객", "없는 틀"] {
            assert_eq!(
                refused(&format!(r#"{{"op": "prop", "type": "{t}", "version": 1, "name": "칸", "format": "text"}}"#)),
                "type",
                "{t}"
            );
        }
        assert_eq!(refused(r#"{"op": "prop", "type": "독서", "version": 3, "name": "상태", "format": "text"}"#), "name");
        assert_eq!(refused(r#"{"op": "prop", "type": "독서", "version": 3, "name": "state", "format": "text"}"#), "name");
        assert_eq!(refused(r#"{"op": "prop", "type": "독서", "version": 3, "name": "칸", "format": "blob"}"#), "format");
        assert_eq!(refused(r#"{"op": "prop", "type": "독서", "version": 3, "name": "칸", "format": "select"}"#), "options");
        assert_eq!(refused(r#"{"op": "prop", "type": "독서", "version": 3, "name": "칸", "format": "text", "options": ["a"]}"#), "options");
        assert_eq!(refused(r#"{"op": "prop", "type": "독서", "version": "3", "name": "칸", "format": "text"}"#), "version");
        assert_eq!(refused(r#"{"op": "option", "type": "독서", "version": 3, "prop": "state", "option": "읽는 중"}"#), "option");
        assert_eq!(refused(r#"{"op": "option", "type": "독서", "version": 3, "prop": "쪽", "option": "x"}"#), "prop");
        assert_eq!(refused(r#"{"op": "option", "type": "독서", "version": 3, "prop": "아무", "option": "x"}"#), "option");
        assert_eq!(refused(r#"{"op": "label", "type": "독서", "version": 3, "prop": "쪽", "label": "상태"}"#), "label");
        assert_eq!(refused(r#"{"op": "label", "type": "독서", "version": 3, "prop": "없음", "label": "x"}"#), "prop");
        assert_eq!(refused(r#"{"op": "drop", "type": "독서", "version": 3, "prop": "쪽"}"#), "op");
        assert_eq!(sent.borrow().len(), 5, "거절한 요청은 API 로 가지 않는다");
    }
}
