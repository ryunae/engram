//! 노트 틀(2026-12-29 옛 화면 `/types` 에서 옮김). 틀은 노트에 칸을 정해 둔 양식이다.
//!
//! 화면: 틀 목록(`/types`, 고칠 수 있는 노트 틀이 앞, 줄을 누르면 그 틀)과 새 틀(이름), 틀 하나(`/types/<이름>`): 칸 목록(줄을 누르면
//! 보이는 이름 바꾸기와 선택지 추가), 칸 추가(이름, 종류, 선택지, 꼭 채움), 본문 틀(그 틀로 본문 없이 만든 항목에 채울 글).
//! 고치는 틀은 노트 틀만이고 루틴과 원고 글은 그 화면이 따로 다룬다(옛 화면과 같다). 칸 지우기와 종류 바꾸기는 없다(값까지 바꾸는
//! 변환이 필요해 API 도 거절한다). 틀 지우기도 없다.
//!
//! 읽기: `GET /types`. 쓰기(사람만, 동작 표의 `type_*`)는 옛 화면과 같은 API 를 부른다. 틀 이름은 숨은 칸 `type` 으로 보낸다.
//! - 새 틀(`POST /types`): 칸 `name`. 같은 이름의 틀이 있으면 type_taken. `PUT /type` 에 종류 note, 빈 칸 목록.
//! - 칸 추가(`POST /types/set/props`): 칸 `v`(읽은 판), `name`, `format`, `options`(쉼표로 나눔), `required`.
//! - 선택지 추가(`POST /types/set/options`): `v`, `prop`, `option`. 선택지가 없는 고르기 칸은 무엇이든 받으니 더하지 않는다.
//! - 보이는 이름 바꾸기(`POST /types/set/labels`): `v`, `prop`, `label`.
//!   이 셋은 지금 틀을 다시 읽어 새 칸 목록을 만들고 `PUT /type` 에 `expected_version`(읽은 판)과 보낸다. 그사이 바뀌었으면
//!   version_conflict, 틀을 쓰는 항목과 어긋나면 API 가 통째로 거절한다(type_in_use, invalid_type).
//! - 본문 틀(`POST /types/set/body`): `body`. `POST /type/body`. 빈 글이면 뗀다.
//!
//! 틀 하나의 주소는 이름을 `quote_plus` 로 적고(점도 `%2E` 로, `.md` 끝말과 헷갈리지 않게) 읽을 때 푼다.
//! API, DB 함수, 마이그레이션은 바꾸지 않았다.

use axum::body::Body;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION, VARY};
use axum::response::Response;
use engram_core::json::Value;
use engram_core::py::quote_plus;

use crate::Web;
use crate::actions::{Action, find};
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Doc, Tab, Toast, You, act_value, inline};
use crate::format::Format;
use crate::guard::Caller;
use crate::words;

pub const PATH: &str = "/types";
/// 틀 하나의 주소 머리.
pub const PREFIX: &str = "/types/";
/// 틀, 칸, 선택지 이름 글자 수(옛 화면과 같다).
pub const NAME_MAX: usize = 40;
/// 고르기 칸 하나의 선택지 수.
pub const OPTIONS_MAX: usize = 30;
/// 칸 추가의 선택지 칸 글자 수(쉼표로 나눈 글 전체).
pub const OPTIONS_TEXT_MAX: usize = 600;
/// 본문 틀 글자 수(DB `core.set_type_body` 와 같다).
pub const BODY_MAX: usize = 40_000;
/// 원고 글 틀. 원고 화면이 따로 다룬다.
pub const MS_TYPE: &str = "원고 글";
/// 이 묶음의 쓰기(동작 이름). `write::run` 이 이 이름이면 [`run`] 으로 넘긴다.
pub const WRITES: [&str; 5] = ["type_new", "type_prop", "type_option", "type_label", "type_body"];
/// 칸 종류(`core.put_type` 이 받는 값)와 화면 이름.
pub const FORMATS: [(&str, &str); 8] = [
    ("text", words::TY_TEXT),
    ("date", words::TY_DATE),
    ("number", words::TY_NUMBER),
    ("select", words::TY_SELECT),
    ("multiselect", words::TY_MULTI),
    ("url", words::TY_URL),
    ("ref", words::TY_REF),
    ("check", words::TY_CHECK),
];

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

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

fn items(v: &Value) -> &[Value] {
    match v {
        Value::List(l) => l,
        _ => &[],
    }
}

fn truthy(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Bool(true)))
}

fn version_of(t: &Value) -> String {
    match get(t, "version") {
        Some(Value::Int(n)) => n.clone(),
        _ => String::new(),
    }
}

/// 틀 하나의 주소.
pub fn href(name: &str) -> String {
    format!("{PREFIX}{}", quote_plus(name).replace('.', "%2E"))
}

/// 주소 끝의 틀 이름(푼 글).
pub fn name_of(seg: &str) -> String {
    engram_core::url::unquote(&seg.replace('+', " "))
}

/// 화면에서 고치는 틀인가. 노트 틀만이고, 루틴과 원고 글은 그 화면이 따로 다룬다(옛 화면 `type_editable` 과 같다).
pub fn editable(t: &Value) -> bool {
    s(t, "kind") == "note" && !matches!(s(t, "name"), engram_core::ROUTINE | MS_TYPE)
}

pub fn format_word(f: &str) -> &str {
    FORMATS.iter().find(|x| x.0 == f).map_or(f, |x| x.1)
}

// --- 내용 ---

/// 틀 목록의 한 줄.
#[derive(Clone, Debug)]
pub struct TypeRow {
    pub name: String,
    pub href: String,
    pub kind: String,
    pub props: usize,
    pub body: bool,
    pub editable: bool,
}

impl TypeRow {
    /// 둘째 줄: 노트가 아닌 틀만 종류, 칸 수, 본문 틀이 있으면 그것.
    pub fn meta(&self) -> Vec<String> {
        let mut m = Vec::new();
        if self.kind != "note" {
            m.push(words::ty_kind(&self.kind).to_owned());
        }
        m.push(words::ty_props(self.props));
        if self.body {
            m.push(words::TY_BODY_ON.to_owned());
        }
        m
    }
}

#[derive(Clone, Debug)]
pub struct TypesList {
    pub rows: Vec<TypeRow>,
    pub new: Option<Act>,
}

/// 틀의 칸 하나.
#[derive(Clone, Debug)]
pub struct Prop {
    pub name: String,
    pub shown: String,
    pub format: String,
    pub options: Vec<String>,
    pub required: bool,
    pub hidden: bool,
    /// 보이는 이름 바꾸기(고칠 수 있는 틀만).
    pub label: Option<Act>,
    /// 선택지 추가(선택지가 있는 고르기 칸만).
    pub option: Option<Act>,
}

impl Prop {
    pub fn meta(&self) -> Vec<String> {
        let mut m = vec![format_word(&self.format).to_owned()];
        if !self.options.is_empty() {
            m.push(self.options.join(", "));
        }
        if self.required {
            m.push(words::TY_REQUIRED.to_owned());
        }
        if self.hidden {
            m.push(words::TY_HIDDEN.to_owned());
        }
        m
    }
}

#[derive(Clone, Debug)]
pub struct TypeOne {
    pub name: String,
    pub kind: String,
    pub version: String,
    pub editable: bool,
    pub props: Vec<Prop>,
    pub body: String,
    pub add: Option<Act>,
    pub body_act: Option<Act>,
}

impl TypeOne {
    /// 머리 둘째 줄: 노트가 아닌 틀만 종류(칸 수는 아래 「칸」 제목에 있다).
    pub fn meta(&self) -> Vec<String> {
        if self.kind == "note" { Vec::new() } else { vec![words::ty_kind(&self.kind).to_owned()] }
    }
}

#[derive(Clone, Debug)]
pub enum TypesView {
    List(Box<TypesList>),
    One(Box<TypeOne>),
}

impl TypesView {
    pub fn acts(&self) -> Vec<&Act> {
        match self {
            TypesView::List(l) => l.new.iter().collect(),
            TypesView::One(t) => {
                t.add.iter().chain(&t.body_act).chain(t.props.iter().flat_map(|p| p.label.iter().chain(&p.option))).collect()
            }
        }
    }
}

fn shown(p: &Value) -> String {
    match s(p, "label") {
        "" => s(p, "name").to_owned(),
        l => l.to_owned(),
    }
}

fn strs(v: &[Value]) -> Vec<String> {
    v.iter().filter_map(|x| if let Value::Str(t) = x { Some(t.clone()) } else { None }).collect()
}

/// 틀 목록(`GET /types` 의 답). 고칠 수 있는 노트 틀이 앞이고 그 안은 API 차례(이름 차례)다.
pub fn rows_of(types: &Value) -> Vec<TypeRow> {
    let all = items(types).iter().filter(|t| !s(t, "name").is_empty());
    let row = |t: &Value| TypeRow {
        name: s(t, "name").to_owned(),
        href: href(s(t, "name")),
        kind: s(t, "kind").to_owned(),
        props: list(t, "props").iter().filter(|p| !s(p, "name").is_empty()).count(),
        body: !s(t, "body").is_empty(),
        editable: editable(t),
    };
    let (mut on, off): (Vec<TypeRow>, Vec<TypeRow>) = all.map(row).partition(|r| r.editable);
    on.extend(off);
    on
}

/// 틀 하나. `can` 이면(쓸 수 있는 사람) 고칠 수 있는 틀에 양식을 단다.
pub fn one_of(t: &Value, can: bool) -> TypeOne {
    let name = s(t, "name").to_owned();
    let version = version_of(t);
    let edit = can && editable(t);
    let base =
        |action: &str| Act::new(find(action), &[], true).map(|a| a.with("type", Some(name.clone())).with("v", Some(version.clone())));
    let props = list(t, "props")
        .iter()
        .filter(|p| !s(p, "name").is_empty())
        .map(|p| {
            let format = s(p, "format").to_owned();
            let options = strs(list(p, "options"));
            let picks = matches!(format.as_str(), "select" | "multiselect");
            let with_prop = |a: Act| a.with("prop", Some(s(p, "name").to_owned()));
            Prop {
                name: s(p, "name").to_owned(),
                shown: shown(p),
                label: edit.then(|| base("type_label").map(with_prop)).flatten(),
                // 선택지가 없는 고르기 칸은 무엇이든 받는다. 하나를 더하면 그 하나만 받게 좁아지니 더하지 않는다
                option: (edit && picks && !options.is_empty() && options.len() < OPTIONS_MAX)
                    .then(|| base("type_option").map(with_prop))
                    .flatten(),
                required: truthy(get(p, "required")),
                hidden: truthy(get(p, "hidden")),
                format,
                options,
            }
        })
        .collect();
    TypeOne {
        kind: s(t, "kind").to_owned(),
        editable: editable(t),
        body: s(t, "body").to_owned(),
        add: edit.then(|| base("type_prop")).flatten(),
        body_act: edit.then(|| Act::new(find("type_body"), &[], true).map(|a| a.with("type", Some(name.clone())))).flatten(),
        props,
        version,
        name,
    }
}

// --- 읽기 ---

/// 주소로 받는 알림 코드(해낸 것).
pub const DID_CODES: [&str; 5] = ["type_made", "type_prop_added", "type_option_added", "type_label_saved", "type_body_saved"];
/// 주소로 받는 알림 코드(거절).
pub const SAY_CODES: &[&str] = &[
    "type_taken",
    "type_bad_name",
    "type_bad_format",
    "type_bad_options",
    "type_bad_prop",
    "type_bad_option",
    "type_bad_label",
    "type_locked",
    "type_in_use",
    "invalid_type",
    "version_conflict",
    "not_found",
    "too_long",
    "form_busy",
    // API 가 받고 거절한 것(그 밖의 까닭)도 알린다. 빠지면 아무 말 없이 화면만 다시 열려 된 줄 안다
    "api_refused",
    "api_down",
    "api_timeout",
    "api_broken",
];

fn toast(did: Option<&str>, say: Option<&str>) -> Option<Toast> {
    if let Some(code) = say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::ty_say(code).to_owned(), warn: true, undo: None });
    }
    let code = did.and_then(|c| DID_CODES.iter().find(|x| **x == c))?;
    Some(Toast { code, text: words::ty_did(code).to_owned(), warn: false, undo: None })
}

fn fail(e: ApiFail) -> Doc {
    match e {
        ApiFail::Refused(404, _) => Doc::fail(404, "not_found", None),
        e => {
            let (code, why) = e.status();
            Doc::fail(code, why, None)
        }
    }
}

/// 틀 화면(`/types`, `/types/<이름>`). `name` 이 없으면 목록이다.
pub async fn page(web: &Web, who: &Caller, name: Option<&str>, did: Option<&str>, say: Option<&str>) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let types = match web.api.get(b, PATH.to_owned()).await {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let can = you.can_write() && you.can(find("type_new"));
    let (path, title, view) = match name {
        None => {
            let new = can.then(|| Act::new(find("type_new"), &[], true)).flatten().map(crate::once::keyed);
            (PATH.to_owned(), words::TY_TITLE.to_owned(), TypesView::List(Box::new(TypesList { rows: rows_of(&types), new })))
        }
        Some(n) => {
            let Some(t) = items(&types).iter().find(|t| s(t, "name") == n) else { return Doc::fail(404, "not_found", None) };
            (href(n), format!("{n} | {}", words::TY_TITLE), TypesView::One(Box::new(one_of(t, can))))
        }
    };
    let mut d = Doc::page(path, title, Tab::Notes, you);
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.toast = toast(did, say);
    d.blocks.push(Block::Types(Box::new(view)));
    d
}

// --- .json, .md ---

fn row_json(r: &TypeRow) -> Value {
    Value::dict([
        ("name", Value::str(&r.name)),
        ("href", Value::str(&r.href)),
        ("kind", Value::str(&r.kind)),
        ("props", Value::Int(r.props.to_string())),
        ("body", Value::Bool(r.body)),
        ("editable", Value::Bool(r.editable)),
    ])
}

fn opt_act(a: Option<&Act>) -> Value {
    a.map_or(Value::Null, act_value)
}

pub fn to_json(v: &TypesView) -> Value {
    match v {
        TypesView::List(l) => Value::dict([
            ("role", Value::str(crate::role::TYPES)),
            ("types", Value::List(l.rows.iter().map(row_json).collect())),
            ("new", opt_act(l.new.as_ref())),
        ]),
        TypesView::One(t) => Value::dict([
            ("role", Value::str(crate::role::TYPES)),
            ("name", Value::str(&t.name)),
            ("kind", Value::str(&t.kind)),
            ("version", Value::Int(if t.version.is_empty() { "0".to_owned() } else { t.version.clone() })),
            ("editable", Value::Bool(t.editable)),
            ("body", Value::str(&t.body)),
            (
                "props",
                Value::List(
                    t.props
                        .iter()
                        .map(|p| {
                            Value::dict([
                                ("name", Value::str(&p.name)),
                                ("label", Value::str(&p.shown)),
                                ("format", Value::str(&p.format)),
                                ("options", Value::List(p.options.iter().map(Value::str).collect())),
                                ("required", Value::Bool(p.required)),
                                ("hidden", Value::Bool(p.hidden)),
                                ("rename", opt_act(p.label.as_ref())),
                                ("add_option", opt_act(p.option.as_ref())),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("add", opt_act(t.add.as_ref())),
            ("set_body", opt_act(t.body_act.as_ref())),
        ]),
    }
}

pub fn to_md(v: &TypesView) -> String {
    match v {
        TypesView::List(l) => {
            let mut out = format!("## {} {}\n\n", words::TY_TITLE, l.rows.len());
            for r in &l.rows {
                let mut cells = vec![format!("[{}]({}.md)", inline(&r.name), r.href)];
                cells.extend(r.meta().iter().map(|m| inline(m)));
                out.push_str(&format!("- {}\n", cells.join(" | ")));
            }
            if let Some(a) = &l.new {
                out.push_str(&format!("\n{} (name)\n", crate::doc::act_line(a).trim_end()));
            }
            out.push('\n');
            out
        }
        TypesView::One(t) => {
            let mut head = vec![inline(&t.name)];
            head.extend(t.meta());
            head.push(words::ty_props(t.props.len()));
            let mut out = format!("## {}\n\n", head.join(" | "));
            for p in &t.props {
                out.push_str(&format!("- {} | {}\n", inline(&p.shown), p.meta().iter().map(|m| inline(m)).collect::<Vec<_>>().join(" | ")));
            }
            if t.props.is_empty() {
                out.push_str(&format!("{}\n", words::TY_PROPS_NONE));
            }
            if let Some(a) = &t.add {
                out.push_str(&format!("\n{} (name, format, options, required)\n", crate::doc::act_line(a).trim_end()));
            }
            if let Some(a) = &t.body_act {
                out.push_str(&format!("{} (body)\n", crate::doc::act_line(a).trim_end()));
            }
            out.push('\n');
            out
        }
    }
}

// --- 쓰기 ---

/// 앞뒤 빈칸을 뗀 1~40자 이름. 보이지 않는 글자뿐이거나 제어 글자가 있으면 None.
pub fn clean_name(raw: &str) -> Option<String> {
    let t = raw.trim();
    (!t.is_empty() && t.chars().count() <= NAME_MAX && !t.chars().any(char::is_control) && t.chars().any(|c| !c.is_whitespace()))
        .then(|| engram_core::nfc(t))
}

/// 쉼표로 나눈 선택지(겹친 것은 하나로). 30개를 넘거나 이름이 틀리면 None.
pub fn options_of(raw: &str) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for part in raw.split(',').filter(|p| !p.trim().is_empty()) {
        let name = clean_name(part)?;
        if !out.contains(&name) {
            out.push(name);
        }
    }
    (out.len() <= OPTIONS_MAX).then_some(out)
}

/// 거절: (상태 코드, 알림 코드).
pub type Fail = (u16, &'static str);

/// 해낸 것: 알림 코드와 돌아갈 틀 이름.
#[derive(Clone)]
pub struct Did {
    pub code: &'static str,
    pub name: String,
}

fn field<'a>(form: &'a [(String, String)], k: &str) -> Option<&'a str> {
    form.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

fn fail_of(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(409, w) if w == "version_conflict" => (409, "version_conflict"),
        ApiFail::Refused(_, w) if w == "type_in_use" => (409, "type_in_use"),
        ApiFail::Refused(_, w) if w == "invalid_type" => (422, "invalid_type"),
        ApiFail::Refused(404, _) => (404, "not_found"),
        _ => e.status(),
    }
}

/// 칸 목록에서 이름이나 보이는 이름이 `name` 과 같은 칸(`skip` 번째는 뺀다)이 있는가. 있으면 화면에서 둘을 가릴 수 없다.
fn clash(props: &[Value], name: &str, skip: Option<usize>) -> bool {
    props.iter().enumerate().any(|(i, p)| Some(i) != skip && (s(p, "name") == name || shown(p) == name))
}

/// 칸 하나를 바꾼 새 칸 목록. 옛 화면 `edits::types_act` 와 같은 검사다.
pub fn changed_props(t: &Value, op: &str, form: &[(String, String)]) -> Result<Vec<Value>, &'static str> {
    let mut props = list(t, "props").to_vec();
    if op == "type_prop" {
        let name = clean_name(field(form, "name").unwrap_or("")).ok_or("type_bad_name")?;
        let format = field(form, "format").filter(|f| FORMATS.iter().any(|x| x.0 == *f)).ok_or("type_bad_format")?;
        if clash(&props, &name, None) {
            return Err("type_bad_name");
        }
        let options = options_of(field(form, "options").unwrap_or("")).ok_or("type_bad_options")?;
        // 고르는 칸은 선택지가 있어야 하고, 다른 칸은 선택지를 받지 않는다
        if matches!(format, "select" | "multiselect") == options.is_empty() {
            return Err("type_bad_options");
        }
        let mut p = indexmap::IndexMap::new();
        p.insert("name".to_owned(), Value::Str(name));
        p.insert("format".to_owned(), Value::str(format));
        if !options.is_empty() {
            p.insert("options".to_owned(), Value::List(options.into_iter().map(Value::Str).collect()));
        }
        if field(form, "required").is_some_and(|v| !v.is_empty()) {
            p.insert("required".to_owned(), Value::Bool(true));
        }
        props.push(Value::Dict(p));
        return Ok(props);
    }
    let prop = field(form, "prop").unwrap_or("");
    let at = props.iter().position(|p| !prop.is_empty() && s(p, "name") == prop).ok_or("type_bad_prop")?;
    if op == "type_label" {
        let label = clean_name(field(form, "label").unwrap_or("")).ok_or("type_bad_label")?;
        if clash(&props, &label, Some(at)) {
            return Err("type_bad_label");
        }
        if let Value::Dict(m) = &mut props[at] {
            m.insert("label".to_owned(), Value::Str(label));
        }
        return Ok(props);
    }
    let option = clean_name(field(form, "option").unwrap_or("")).ok_or("type_bad_option")?;
    let Value::Dict(m) = &mut props[at] else { return Err("type_bad_prop") };
    if !matches!(m.get("format"), Some(Value::Str(f)) if f == "select" || f == "multiselect") {
        return Err("type_bad_prop");
    }
    let mut opts = match m.get("options") {
        Some(Value::List(l)) => l.clone(),
        _ => Vec::new(),
    };
    if opts.is_empty() || opts.len() >= OPTIONS_MAX || opts.iter().any(|x| matches!(x, Value::Str(o) if *o == option)) {
        return Err("type_bad_option");
    }
    opts.push(Value::Str(option));
    m.insert("options".to_owned(), Value::List(opts));
    Ok(props)
}

fn owner(web: &Web) -> Value {
    web.cfg.owner.as_deref().map_or(Value::Null, Value::str)
}

/// 쓰기 하나(동작 이름 `name`). 사람만 오고(동작 표가 봇을 막는다) 주인 토큰과 이름표로 API 를 부른다.
pub async fn act(web: &Web, who: &Caller, name: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    let b = bearer(who, || web.cfg.owner_token());
    let types = web.api.get(b.clone(), PATH.to_owned()).await.map_err(fail_of)?;
    if name == "type_new" {
        let new = clean_name(field(form, "name").unwrap_or("")).ok_or((422, "type_bad_name"))?;
        // 같은 이름의 틀이 있으면 그 틀을 덮지 않는다(루틴과 원고 글은 API 가 따로 만든다)
        if items(&types).iter().any(|t| s(t, "name") == new) || new == engram_core::ROUTINE || new == MS_TYPE {
            return Err((409, "type_taken"));
        }
        let body = Value::dict([
            ("actor", owner(web)),
            ("name", Value::str(&new)),
            ("kind", Value::str("note")),
            ("props", Value::List(Vec::new())),
        ]);
        web.api.send(b, "PUT", "/type", &body).await.map_err(fail_of)?;
        return Ok(Did { code: "type_made", name: new });
    }
    let tname = field(form, "type").unwrap_or("");
    let t = items(&types).iter().find(|t| !tname.is_empty() && s(t, "name") == tname).ok_or((404, "not_found"))?;
    if !editable(t) {
        return Err((403, "type_locked"));
    }
    if name == "type_body" {
        let text = field(form, "body").unwrap_or("").replace("\r\n", "\n");
        if text.chars().count() > BODY_MAX {
            return Err((422, "too_long"));
        }
        // 빈칸뿐이면 본문 틀을 뗀다
        let text = if text.trim().is_empty() { String::new() } else { text };
        let body = Value::dict([("actor", owner(web)), ("name", Value::str(tname)), ("body", Value::Str(text))]);
        web.api.send(b, "POST", "/type/body", &body).await.map_err(fail_of)?;
        return Ok(Did { code: "type_body_saved", name: tname.to_owned() });
    }
    let v = field(form, "v")
        .filter(|v| !v.is_empty() && v.len() <= 9 && v.bytes().all(|c| c.is_ascii_digit()))
        .ok_or((409, "version_conflict"))?;
    if v != version_of(t) {
        return Err((409, "version_conflict"));
    }
    let props = changed_props(t, name, form).map_err(|c| (422, c))?;
    let empty = Value::List(Vec::new());
    let body = Value::dict([
        ("actor", owner(web)),
        ("name", Value::str(tname)),
        ("kind", Value::str("note")),
        ("subkinds", get(t, "subkinds").cloned().unwrap_or_else(|| empty.clone())),
        ("statuses", get(t, "statuses").cloned().unwrap_or(empty)),
        ("props", Value::List(props)),
        ("expected_version", Value::Int(v.to_owned())),
    ]);
    web.api.send(b, "PUT", "/type", &body).await.map_err(fail_of)?;
    let code = match name {
        "type_prop" => "type_prop_added",
        "type_option" => "type_option_added",
        _ => "type_label_saved",
    };
    Ok(Did { code, name: tname.to_owned() })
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

/// 동작 표의 `type_*` 쓰기(`write::run` 이 칸을 읽어 넘긴다). 화면 양식은 그 틀로 303(거절이면 `?say=`), `.json`·`.md` 는 결과를 바로 준다.
pub async fn run(web: &Web, who: &Caller, action: &'static Action, form: &[(String, String)], fmt: Format) -> Response {
    let back = match field(form, "type") {
        Some(t) if action.name != "type_new" && !t.is_empty() => href(t),
        _ => PATH.to_owned(),
    };
    let work = || act(web, who, action.name, form);
    let got = match action.name {
        // 새 틀을 두 번 누르면 둘째가 「같은 이름」으로 거절된다. 양식 열쇠로 첫째의 답을 준다
        "type_new" => web.once.made(action.name, form, (409, "form_busy"), work).await,
        // 판을 든 칸 고치기는 둘째가 「판이 바뀜」으로 거절된다. 같은 양식이면 첫째의 답을 준다(본문 틀은 판이 없고 두 번 해도 같다)
        _ => web.once.same(who, action.name, PATH, form, (409, "form_busy"), work).await,
    };
    // API 에 닿지 못하면 친 글(이름, 선택지, 본문 틀)을 「다시 저장」 양식으로 남긴다(돌아갈 틀 화면도 열리지 않는다)
    if let (Format::Html, Err((status, code))) = (fmt, &got) {
        let shown = [
            ("name", words::TY_NAME, false),
            ("label", words::TY_LABEL, false),
            ("option", words::TY_OPTION, false),
            ("options", words::TY_OPTIONS, false),
            ("body", words::TY_BODY, true),
        ];
        if let Some(mut d) = crate::doc::Doc::kept(*status, code, action.path.to_owned(), form, &shown) {
            crate::views::fill_menu(web, who, &mut d).await;
            return crate::views::render(web, &d, Format::Html);
        }
    }
    match (fmt, got) {
        (Format::Html, Ok(d)) => see(format!("{}?did={}", href(&d.name), d.code)),
        (Format::Html, Err((_, code))) => see(format!("{back}?say={code}")),
        (Format::Json, Ok(d)) => {
            let out = Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str(d.code)),
                ("text", Value::str(words::ty_did(d.code))),
                ("type", Value::str(&d.name)),
                ("href", Value::str(href(&d.name))),
            ]);
            reply(200, fmt, format!("{}\n", engram_core::json::dumps_indent(&out)))
        }
        (fmt, Ok(d)) => reply(200, fmt, format!("# {}\n\n- type: {}\n- href: {}\n", words::ty_did(d.code), inline(&d.name), href(&d.name))),
        (Format::Json, Err((status, code))) => {
            let out = Value::dict([("error", Value::str(code)), ("text", Value::str(words::ty_say(code)))]);
            reply(status, fmt, format!("{}\n", engram_core::json::dumps_indent(&out)))
        }
        (fmt, Err((status, code))) => reply(status, fmt, format!("> {} ({code})\n", words::ty_say(code))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(s: &str) -> Value {
        engram_core::json::loads(s).unwrap()
    }

    const TYPES: &str = r##"[
        {"name": "고객", "kind": "project", "subkinds": ["client"], "statuses": [], "version": 2, "props": [{"name": "담당", "format": "text"}]},
        {"name": "독서", "kind": "note", "subkinds": [], "statuses": [], "version": 3, "body": "# {{title}}", "props": [
            {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중"], "required": true},
            {"name": "쪽", "format": "number"}, {"name": "아무", "format": "select"}]},
        {"name": "루틴", "kind": "note", "subkinds": [], "statuses": [], "version": 1, "props": []},
        {"name": "원고 글", "kind": "note", "subkinds": [], "statuses": [], "version": 1, "props": []}]"##;

    fn form(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    #[test]
    fn editable_note_types_come_first() {
        let rows = rows_of(&j(TYPES));
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["독서", "고객", "루틴", "원고 글"]);
        assert_eq!(rows[0].meta(), ["칸 3개", "본문 틀 있음"]);
        assert_eq!(rows[1].meta(), ["프로젝트", "칸 1개"]);
        assert_eq!(href("책.md 1"), "/types/%EC%B1%85%2Emd+1");
        assert_eq!(name_of("%EC%B1%85%2Emd+1"), "책.md 1");
    }

    #[test]
    fn only_safe_prop_changes_pass() {
        let all = j(TYPES);
        let t = &items(&all)[1];
        let names = |p: &[Value]| p.iter().map(|x| s(x, "name").to_owned()).collect::<Vec<_>>();
        let got =
            changed_props(t, "type_prop", &form(&[("name", " 별점 "), ("format", "select"), ("options", "1, 2,1,,"), ("required", "1")]))
                .unwrap();
        assert_eq!(names(&got), ["state", "쪽", "아무", "별점"]);
        assert_eq!(
            engram_core::json::dumps(&got[3], false, false),
            r#"{"name": "별점", "format": "select", "options": ["1", "2"], "required": true}"#
        );
        let got = changed_props(t, "type_option", &form(&[("prop", "state"), ("option", "다 읽음")])).unwrap();
        assert_eq!(strs(list(&got[0], "options")), ["읽는 중", "다 읽음"]);
        let got = changed_props(t, "type_label", &form(&[("prop", "쪽"), ("label", "쪽수")])).unwrap();
        assert_eq!(s(&got[1], "label"), "쪽수");
        for (op, f, code) in [
            ("type_prop", vec![("name", "상태"), ("format", "text")], "type_bad_name"),
            ("type_prop", vec![("name", "state"), ("format", "text")], "type_bad_name"),
            ("type_prop", vec![("name", "칸"), ("format", "blob")], "type_bad_format"),
            ("type_prop", vec![("name", "칸"), ("format", "select")], "type_bad_options"),
            ("type_prop", vec![("name", "칸"), ("format", "text"), ("options", "a")], "type_bad_options"),
            ("type_prop", vec![("name", " "), ("format", "text")], "type_bad_name"),
            ("type_option", vec![("prop", "state"), ("option", "읽는 중")], "type_bad_option"),
            ("type_option", vec![("prop", "쪽"), ("option", "x")], "type_bad_prop"),
            ("type_option", vec![("prop", "아무"), ("option", "x")], "type_bad_option"),
            ("type_label", vec![("prop", "쪽"), ("label", "상태")], "type_bad_label"),
            ("type_label", vec![("prop", "없음"), ("label", "x")], "type_bad_prop"),
        ] {
            assert_eq!(changed_props(t, op, &form(&f)).err(), Some(code), "{op} {f:?}");
        }
    }

    #[test]
    fn forms_only_on_editable_types_for_writers() {
        let all = j(TYPES);
        let book = one_of(&items(&all)[1], true);
        assert!(book.add.is_some() && book.body_act.is_some());
        assert_eq!(
            book.props.iter().map(|p| (p.label.is_some(), p.option.is_some())).collect::<Vec<_>>(),
            [(true, true), (true, false), (true, false)]
        );
        assert_eq!(book.props[0].meta(), ["고르기", "읽는 중", "꼭 채움"]);
        let read_only = one_of(&items(&all)[1], false);
        assert!(read_only.add.is_none() && read_only.props.iter().all(|p| p.label.is_none()));
        for i in [0, 2, 3] {
            let t = one_of(&items(&all)[i], true);
            assert!(!t.editable && t.add.is_none() && t.body_act.is_none(), "{}", t.name);
        }
    }
}
