//! 노트 파일 가져오기(2026-12-29 옛 화면 노트 목록의 「파일 가져오기」에서 옮김). `.md`, `.markdown`, `.txt` 를 여러 개 골라 한 번에
//! 노트로 만든다. 스크립트 없이 되는 양식이다(`multipart/form-data`, 파일 칸 `files` 여럿과 글 칸 `tags`). 새 노트 화면에서 간다.
//!
//! 파일 하나를 노트로 바꾸는 규칙은 옛 화면(edit.js `ilog`)과 같다.
//! - 글자: UTF-8(앞의 BOM 은 뺀다)로 읽고, 안 되면 EUC-KR(윈도 메모장)로 읽는다. 둘 다 안 되면 건너뛴다.
//! - 줄바꿈은 `\n` 하나로, 줄바꿈과 탭 말고 숨은 글자(`engram_core::hidden`)는 뺀다.
//! - 맨 앞 YAML 머리말(`---` 줄 사이)은 본문 끝의 접는 문단 `> [!note]- 원래 속성` 으로 옮긴다.
//! - 첫 글줄이 `# 제목` 이면 그 글이 제목이고, 아니면 파일 이름(끝말 뺌)이, 그것도 비면 「가져온 노트」가 제목이다.
//! - 한 번에 50개, 한 파일 4만 자까지(16만 바이트가 넘는 파일은 읽지 않는다). 고른 태그가 모든 노트에 붙는다.
//!
//! 쓰기: 파일마다 `POST /capture` 에 노트 하나. 보내는 글과 접수 열쇠(`source_key`)는 옛 화면과 같다(edit.js `ilog`·`irid` 와
//! statuspage `note`): 글은 「제목 줄, 본문」, 열쇠는 `dashboard:` 뒤에 `JSON.stringify([글, 태그])` 의 SHA-256 앞 16바이트,
//! 노트는 그 글의 첫 줄이 제목이고 나머지가 본문이다(본문에 `# 제목` 줄은 없다). 그래서 같은 파일을 다시 가져오면 어느 화면에서
//! 가져왔든 API 가 새로 만들지 않는다(`replayed`): 「이미 있음」, 그 노트가 휴지통에 있으면 「휴지통에 있음」으로 센다. 결과 화면을
//! 새로 고쳐 다시 보내도 노트가 늘지 않는다. 태그는 같은 차례여야 같은 열쇠다. 옛 화면이 HTTPS 가 아니어서 무작위 열쇠를 쓴 것은
//! 맞추지 못한다. 비밀 값처럼 보이는 글(API 422 `secret`)과 API 가 받지 않는 글(400)은 건너뛰고, API 에 닿지 않으면 거기서
//! 멈춘다(남은 파일은 「보내지 못함」).
//!
//! 답: 화면 양식은 결과를 그 자리에서 그린다(200, 가져온 노트와 건너뛴 파일, 다시 고르는 양식). `.json`·`.md` 는 같은 결과를 준다.
//! API, DB 함수, 마이그레이션은 바꾸지 않았다.

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, VARY};
use axum::response::Response;
use engram_core::json::{Value, dumps_indent};
use engram_core::{nfc, py};
use sha2::{Digest, Sha256};

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Doc, Tab, Toast, You, act_line, act_value, inline};
use crate::format::Format;
use crate::guard::Caller;
use crate::upload::Upload;
use crate::views::item::{NOTE_EDIT_MAX, PREFIX, TITLE_MAX};
use crate::words;

pub const PATH: &str = "/notes/import";
/// 한 번에 가져오는 파일 수(옛 화면과 같다).
pub const FILES_MAX: usize = 50;
/// 한 파일의 글자 수(노트 본문 끝과 같다).
pub const CHARS_MAX: usize = NOTE_EDIT_MAX;
/// 이 바이트가 넘는 파일은 읽지 않는다(한 글자 4바이트까지, 옛 화면과 같다).
pub const FILE_BYTES_MAX: usize = 4 * CHARS_MAX;
/// 양식 본문 전체의 한도.
pub const BODY_MAX: usize = FILES_MAX * FILE_BYTES_MAX + 64 * 1024;
/// 파일 칸이 고르게 하는 파일.
pub const ACCEPT: &str = ".md,.markdown,.txt,text/markdown,text/plain";
const EXTS: [&str; 3] = [".md", ".markdown", ".txt"];
/// 파일 이름이 비었을 때의 제목.
const UNTITLED: &str = "가져온 노트";
/// 결과 줄에 보이는 파일 이름 글자 수.
const NAME_MAX: usize = 200;

type Fail = (u16, &'static str);

/// 파일 하나가 어떻게 됐는지.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Made,
    Had,
    Gone,
    Skipped(&'static str),
    Unsent,
}

impl State {
    pub fn code(self) -> &'static str {
        match self {
            State::Made => "made",
            State::Had => "had",
            State::Gone => "gone",
            State::Skipped(_) => "skipped",
            State::Unsent => "unsent",
        }
    }

    /// 줄에 붙는 말. 만든 것은 붙이지 않는다(예외만 적는다).
    pub fn word(self) -> Option<&'static str> {
        match self {
            State::Made => None,
            State::Had => Some(words::NI_HAD),
            State::Gone => Some(words::NI_GONE),
            State::Skipped(why) => Some(words::ni_why(why)),
            State::Unsent => Some(words::NI_UNSENT),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileRow {
    pub name: String,
    /// 만든(또는 이미 있는) 노트의 제목. 건너뛴 파일은 비었다.
    pub title: String,
    pub id: Option<String>,
    pub state: State,
}

impl FileRow {
    pub fn href(&self) -> Option<String> {
        self.id.as_ref().map(|id| format!("{PREFIX}{id}"))
    }

    /// 줄의 둘째 줄: 제목과 다르면 파일 이름, 예외면 그 말.
    pub fn meta(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.id.is_some() && self.name != self.title && file_title(&self.name) != self.title {
            out.push(self.name.clone());
        }
        out.extend(self.state.word().map(str::to_owned));
        out
    }
}

#[derive(Clone, Debug)]
pub struct ImportView {
    /// 가져오기 양식(쓸 수 없는 기기는 없다).
    pub act: Option<Act>,
    /// 거절되거나 가져온 뒤 다시 채우는 태그 칸.
    pub tags: String,
    pub rows: Vec<FileRow>,
    /// 중간에 멈춘 까닭(API 에 닿지 않음 등).
    pub stop: Option<&'static str>,
}

impl ImportView {
    pub fn acts(&self) -> Vec<&Act> {
        self.act.iter().collect()
    }

    fn count(&self, f: impl Fn(State) -> bool) -> usize {
        self.rows.iter().filter(|r| f(r.state)).count()
    }

    /// (만듦, 이미 있음, 휴지통, 건너뜀과 못 보냄)
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        (
            self.count(|s| s == State::Made),
            self.count(|s| s == State::Had),
            self.count(|s| s == State::Gone),
            self.count(|s| matches!(s, State::Skipped(_) | State::Unsent)),
        )
    }

    pub fn summary(&self) -> String {
        let (made, had, gone, left) = self.counts();
        words::ni_done(made, had, gone, left, self.stop)
    }
}

// --- 파일을 노트 글로 ---

/// 바이트를 글로. UTF-8(BOM 뺌), 안 되면 EUC-KR. 둘 다 아니면 없다.
pub fn decode(b: &[u8]) -> Option<String> {
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
    if let Ok(s) = std::str::from_utf8(b) {
        return Some(s.to_owned());
    }
    encoding_rs::EUC_KR.decode_without_bom_handling_and_without_replacement(b).map(|c| c.into_owned())
}

/// 맨 앞 YAML 머리말(`---` 줄로 열고 닫는다): (머리말 안, 그 뒤 글).
fn front(t: &str) -> Option<(&str, &str)> {
    let rest = t.strip_prefix("---\n")?;
    let mut from = 0;
    while let Some(i) = rest[from..].find("\n---") {
        let at = from + i;
        let tail = rest[at + 4..].trim_start_matches([' ', '\t']);
        if tail.is_empty() {
            return Some((&rest[..at], ""));
        }
        if let Some(after) = tail.strip_prefix('\n') {
            return Some((&rest[..at], after));
        }
        from = at + 1;
    }
    None
}

/// 첫 글줄의 `# 제목`: (제목, 그 줄 뒤 글). 끝의 닫는 `#` 는 뺀다.
fn heading(t: &str) -> Option<(String, &str)> {
    let r = t.trim_start().strip_prefix('#')?;
    if !r.starts_with([' ', '\t']) {
        return None;
    }
    let (line, rest) = r.split_once('\n').unwrap_or((r, ""));
    let title = line.trim_end_matches([' ', '\t', '#']).trim();
    (!title.is_empty()).then(|| (title.to_owned(), rest))
}

/// 파일 이름에서 끝말을 뺀 제목(비면 「가져온 노트」).
pub fn file_title(name: &str) -> String {
    let low = name.to_lowercase();
    let cut = EXTS.iter().find(|e| low.ends_with(*e)).map_or(name.len(), |e| name.len() - e.len());
    let t = name.get(..cut).unwrap_or(name).trim();
    let t = if t.is_empty() { UNTITLED } else { t };
    t.chars().take(TITLE_MAX).collect()
}

/// 파일 이름(폴더는 떼고 숨은 글자는 뺀다).
fn clean_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let name: String = base.chars().filter(|c| !engram_core::hidden(*c)).take(NAME_MAX).collect();
    let name = name.trim();
    if name.is_empty() { UNTITLED.to_owned() } else { name.to_owned() }
}

/// 파일 글을 (제목, 본문)으로. 본문은 `# 제목` 줄 없이, 머리말은 끝의 접는 문단으로.
pub fn shape(name: &str, raw: &str) -> (String, String) {
    let t: String =
        raw.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|&c| c == '\n' || c == '\t' || !engram_core::hidden(c)).collect();
    let (meta, t) = match front(&t) {
        Some((m, rest)) => (m.trim().to_owned(), rest),
        None => (String::new(), t.as_str()),
    };
    let (title, body) = match heading(t) {
        Some((h, rest)) => (h, rest),
        None => (file_title(name), t),
    };
    let mut body = body.trim().to_owned();
    if !meta.is_empty() {
        if !body.is_empty() {
            body.push_str("\n\n");
        }
        body.push_str("> [!note]- 원래 속성\n");
        body.push_str(&meta.lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n"));
    }
    (title, body)
}

/// 올린 파일 하나를 보낼 글(옛 화면 edit.js `ilog` 와 같다). 안 되면 건너뛰는 까닭.
pub fn note_of(up: &Upload, name: &str) -> Result<String, &'static str> {
    let low = name.to_lowercase();
    if !EXTS.iter().any(|e| low.ends_with(e)) && !up.mime.starts_with("text/") {
        return Err("not_text");
    }
    if up.bytes.len() > FILE_BYTES_MAX {
        return Err("too_long");
    }
    let text = decode(&up.bytes).ok_or("unreadable")?;
    let (title, body) = shape(name, &text);
    let log = log_of(&title, &body);
    if log.chars().count() > CHARS_MAX {
        return Err("too_long");
    }
    Ok(log)
}

/// 보낼 글: 제목 줄, 본문이 있으면 줄바꿈 하나 뒤에 본문(옛 화면 edit.js `ilog` 의 끝).
pub fn log_of(title: &str, body: &str) -> String {
    if body.is_empty() { title.to_owned() } else { format!("{title}\n{body}") }
}

/// `JSON.stringify` 가 글 하나를 적는 모양(따옴표까지). 숨은 글자는 이미 빠졌지만 규칙대로 다 적는다.
fn js_str(out: &mut String, s: &str) {
    use std::fmt::Write;
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// 접수 열쇠(옛 화면 edit.js `irid` 와 같다): `JSON.stringify([글, 태그])` 의 UTF-8 SHA-256 앞 16바이트.
pub fn key_of(log: &str, tags: &[String]) -> String {
    let mut j = String::from("[");
    js_str(&mut j, log);
    j.push_str(",[");
    for (i, t) in tags.iter().enumerate() {
        if i > 0 {
            j.push(',');
        }
        js_str(&mut j, t);
    }
    j.push_str("]]");
    Sha256::digest(j.as_bytes())[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// 옛 화면 제목 길이(statuspage `LOG_TITLE`). 첫 줄이 이보다 길면 117자와 「...」이 제목이고 본문은 글 전체다.
const LOG_TITLE: usize = 120;

/// 옛 화면 서버가 노트 남기기 글로 API 에 보내던 (글, 제목, 본문, 태그)(statuspage `clean`, `split_text`): NFC 로 바꾸고 앞뒤
/// 빈칸을 뗀 글의 첫 줄이 제목, 나머지가 본문이다. 같은 열쇠에 같은 것을 보내야 API 가 앞서 만든 노트를 돌려준다(`replayed`).
pub fn old_note(log: &str, tags: &[String]) -> (String, String, String, Vec<String>) {
    let text = py::strip(&nfc(log)).to_owned();
    let (first, rest) = text.split_once('\n').unwrap_or((text.as_str(), ""));
    let first = py::strip(first);
    let (title, body) = if first.chars().count() > LOG_TITLE {
        (format!("{}...", py::strip_end(&py::slice(first, 0, LOG_TITLE - 3))), text.clone())
    } else {
        (first.to_owned(), py::strip(rest).to_owned())
    };
    let tags = tags.iter().map(|t| py::strip(&nfc(t)).to_owned()).collect();
    (text, title, body, tags)
}

// --- 보내기 ---

/// 보내지 못한 까닭: 이 파일만 건너뛰기, 또는 여기서 멈추기.
enum Miss {
    Skip(&'static str),
    Stop(&'static str),
}

fn miss_of(e: ApiFail) -> Miss {
    match &e {
        ApiFail::Refused(422, w) if w == "secret" => Miss::Skip("secret"),
        ApiFail::Refused(409, w) if w == "source_key_reused" => Miss::Skip("key_reused"),
        ApiFail::Refused(400, _) => Miss::Skip("bad_text"),
        _ => Miss::Stop(e.status().1),
    }
}

fn dict(pairs: Vec<(&str, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

async fn send(web: &Web, who: &Caller, log: &str, tags: &[String]) -> Result<(Option<String>, String, State), Miss> {
    let key = key_of(log, tags);
    let (text, title, body, tags) = old_note(log, tags);
    let item = vec![
        ("kind", Value::str("note")),
        ("title", Value::str(&title)),
        ("body", Value::Str(body)),
        // 옛 화면 서버는 태그가 없어도 빈 목록을 보냈다
        ("tags", Value::List(tags.into_iter().map(Value::Str).collect())),
    ];
    let mut req = vec![
        // 옛 화면 서버가 붙이던 머리(statuspage `source`)
        ("source_key", Value::str(format!("dashboard:{key}"))),
        ("said_by", Value::str("user")),
        ("text", Value::Str(text)),
        ("items", Value::List(vec![dict(item)])),
    ];
    req.extend(crate::notes_write::owner(web));
    let out = web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/capture", &dict(req)).await.map_err(miss_of)?;
    let replayed = matches!(get(&out, "replayed"), Some(Value::Bool(true)));
    let made = match get(&out, "items") {
        Some(Value::List(l)) => l.first(),
        _ => None,
    };
    let id = made.and_then(|m| match get(m, "id") {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    });
    let shown = made.and_then(|m| match get(m, "title") {
        Some(Value::Str(t)) if !t.is_empty() => Some(t.clone()),
        _ => None,
    });
    let gone = made.is_none_or(|m| matches!(get(m, "status"), Some(Value::Str(s)) if s == "cancelled"));
    let state = match (replayed, gone) {
        (false, _) if id.is_none() => return Err(Miss::Stop("api_broken")),
        (false, _) => State::Made,
        (true, true) => State::Gone,
        (true, false) => State::Had,
    };
    Ok((id, shown.unwrap_or(title), state))
}

/// 파일들을 차례로 노트로 만든다. API 에 닿지 않으면 멈추고 남은 파일은 「보내지 못함」이다.
async fn import(web: &Web, who: &Caller, files: &[Upload], tags: &[String]) -> (Vec<FileRow>, Option<&'static str>) {
    let mut rows = Vec::with_capacity(files.len());
    let mut stop = None;
    for up in files {
        let name = clean_name(&up.name);
        let skip = |name: String, why| FileRow { name, title: String::new(), id: None, state: State::Skipped(why) };
        if stop.is_some() {
            rows.push(FileRow { name, title: String::new(), id: None, state: State::Unsent });
            continue;
        }
        let log = match note_of(up, &name) {
            Ok(x) => x,
            Err(why) => {
                rows.push(skip(name, why));
                continue;
            }
        };
        match send(web, who, &log, tags).await {
            Ok((id, title, state)) => rows.push(FileRow { name, title, id, state }),
            Err(Miss::Skip(why)) => rows.push(skip(name, why)),
            Err(Miss::Stop(code)) => {
                stop = Some(code);
                rows.push(FileRow { name, title: String::new(), id: None, state: State::Unsent });
            }
        }
    }
    (rows, stop)
}

// --- 화면 ---

fn view(who: &Caller, tags: &str) -> ImportView {
    let you = You::of(who);
    let act = (you.can_write() && you.can(find("note_import"))).then(|| Act::new(find("note_import"), &[], true)).flatten();
    ImportView { act, tags: tags.to_owned(), rows: Vec::new(), stop: None }
}

fn doc_of(who: &Caller, v: ImportView, toast: Option<Toast>) -> Doc {
    let mut d = Doc::page(PATH, words::NI_TITLE, Tab::Notes, You::of(who));
    d.toast = toast;
    d.blocks.push(Block::NoteImport(Box::new(v)));
    d
}

/// 가져오기 화면(`GET /notes/import`, `?say=` 거절 알림).
pub fn page(who: &Caller, say: Option<&str>) -> Doc {
    const SAY: [&str; 3] = ["files_none", "files_many", "files_big"];
    let toast =
        say.and_then(|c| SAY.iter().find(|x| **x == c)).map(|code| Toast { code, text: words::ni_say(code), warn: true, undo: None });
    doc_of(who, view(who, ""), toast)
}

fn field<'a>(form: &'a [(String, String)], k: &str) -> Option<&'a str> {
    form.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

async fn read(req: Request) -> Result<crate::upload::Many, Fail> {
    let ctype = req.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    let boundary = crate::upload::boundary(&ctype).ok_or((400, "bad_form"))?;
    let raw = to_bytes(req.into_body(), BODY_MAX).await.map_err(|_| (413, "files_big"))?;
    crate::upload::parse_many(&raw, &boundary, "files").map_err(|e| if e == "no_file" { (400, "files_none") } else { (400, "bad_form") })
}

fn reply(status: u16, fmt: Format, text: String) -> Response {
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header(CONTENT_TYPE, fmt.content_type())
        .header(VARY, "Accept")
        .body(Body::from(text))
        .unwrap()
}

/// 양식째 거절. 화면은 고른 태그를 그대로 둔 양식을 다시 그린다.
async fn refuse(web: &Web, who: &Caller, fmt: Format, (status, code): Fail, tags: &str) -> Response {
    match fmt {
        Format::Html => {
            let toast = Toast { code, text: words::ni_say(code), warn: true, undo: None };
            let mut d = doc_of(who, view(who, tags), Some(toast));
            d.status = status;
            crate::views::fill_menu(web, who, &mut d).await;
            crate::views::render(web, &d, fmt)
        }
        Format::Json => {
            let v = Value::dict([("error", Value::str(code)), ("text", Value::str(words::ni_say(code)))]);
            reply(status, fmt, dumps_indent(&v))
        }
        Format::Md => reply(status, fmt, format!("> {} ({code})\n", words::ni_say(code))),
    }
}

/// 가져오기(`POST /notes/import`, 동작 표의 `note_import`, 사람만). `write::run` 이 본문을 읽기 전에 넘긴다.
pub async fn run(web: &Web, who: &Caller, req: Request, fmt: Format) -> Response {
    let (files, form) = match read(req).await {
        Ok(x) => x,
        Err(f) => return refuse(web, who, fmt, f, "").await,
    };
    let tags_text = field(&form, "tags").unwrap_or("");
    let tags = match crate::write::tag_list(tags_text) {
        Ok(t) => t,
        Err(f) => return refuse(web, who, fmt, f, tags_text).await,
    };
    if files.len() > FILES_MAX {
        return refuse(web, who, fmt, (422, "files_many"), tags_text).await;
    }
    let (rows, stop) = import(web, who, &files, &tags).await;
    let mut v = view(who, tags_text);
    v.rows = rows;
    v.stop = stop;
    let (made, ..) = v.counts();
    let warn = stop.is_some() || v.rows.iter().any(|r| matches!(r.state, State::Skipped(_) | State::Unsent));
    let toast = Toast { code: if made > 0 { "note_imported" } else { "note_import_none" }, text: v.summary(), warn, undo: None };
    let mut d = doc_of(who, v, Some(toast));
    crate::views::fill_menu(web, who, &mut d).await;
    crate::views::render(web, &d, fmt)
}

// --- .json, .md ---

fn row_json(r: &FileRow) -> Value {
    let mut out = vec![("name", Value::str(&r.name)), ("state", Value::str(r.state.code()))];
    if let State::Skipped(why) = r.state {
        out.push(("why", Value::str(why)));
    }
    if let (Some(id), Some(href)) = (&r.id, r.href()) {
        out.push(("id", Value::str(id)));
        out.push(("title", Value::str(&r.title)));
        out.push(("href", Value::str(href)));
    }
    dict(out)
}

pub fn to_json(v: &ImportView) -> Value {
    let (made, had, gone, left) = v.counts();
    let n = |x: usize| Value::Int(x.to_string());
    Value::dict([
        ("role", Value::str(crate::role::NOTE_IMPORT)),
        ("action", v.act.as_ref().map_or(Value::Null, act_value)),
        ("send", Value::List(["files", "tags"].iter().map(|k| Value::str(*k)).collect())),
        ("files_max", n(FILES_MAX)),
        ("chars_max", n(CHARS_MAX)),
        ("made", n(made)),
        ("had", n(had)),
        ("gone", n(gone)),
        ("left", n(left)),
        ("stop", v.stop.map_or(Value::Null, Value::str)),
        ("files", Value::List(v.rows.iter().map(row_json).collect())),
    ])
}

pub fn to_md(v: &ImportView) -> String {
    let mut out = format!("## {}\n\n", words::NI_TITLE);
    if let Some(a) = &v.act {
        out.push_str(&format!("{} (multipart `files` {FILES_MAX}개까지, `tags`)\n\n", act_line(a).trim_end()));
    }
    if !v.rows.is_empty() {
        out.push_str(&format!("{}\n\n", v.summary()));
        for r in &v.rows {
            let what = match r.href() {
                Some(h) => format!("[{}]({h})", inline(&r.title)),
                None => inline(&r.name),
            };
            let meta = r.meta();
            if meta.is_empty() {
                out.push_str(&format!("- {what}\n"));
            } else {
                out.push_str(&format!("- {what} | {}\n", meta.iter().map(|m| inline(m)).collect::<Vec<_>>().join(" | ")));
            }
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn up(name: &str, mime: &str, bytes: &[u8]) -> Upload {
        Upload { name: name.to_owned(), mime: mime.to_owned(), bytes: bytes.to_vec(), fields: Vec::new() }
    }

    #[test]
    fn shape_reads_like_the_old_screen() {
        assert_eq!(shape("아침.md", "# 아침 생각 #\r\n\r\n글\r\n"), ("아침 생각".into(), "글".into()));
        assert_eq!(shape("아침.md", "\n\n#  제목\n본문"), ("제목".into(), "본문".into()));
        assert_eq!(shape("아침.MD", "본문만"), ("아침".into(), "본문만".into()));
        assert_eq!(shape(".md", ""), ("가져온 노트".into(), "".into()));
        assert_eq!(shape("a.md", "#붙음\n글"), ("a".into(), "#붙음\n글".into()));
        // 머리말은 끝의 접는 문단으로, 숨은 글자는 빼되 줄바꿈과 탭은 둔다
        let (t, b) = shape("x.md", "---\ntags: [a]\nday: 2026-01-02\n---\n# 회의\n\u{200b}할\t일\u{0}\n");
        assert_eq!(t, "회의");
        assert_eq!(b, "할\t일\n\n> [!note]- 원래 속성\n> tags: [a]\n> day: 2026-01-02");
        assert_eq!(shape("x.txt", "---\nk: v\n---  "), ("x".into(), "> [!note]- 원래 속성\n> k: v".into()));
        // 닫는 줄이 없거나 ---- 면 머리말이 아니다
        assert_eq!(shape("x.txt", "---\nk: v\n----\n글").1, "---\nk: v\n----\n글");
    }

    #[test]
    fn decode_falls_back_to_euc_kr() {
        assert_eq!(decode("\u{feff}가나".as_bytes()).as_deref(), Some("가나"));
        assert_eq!(decode(&[0xB0, 0xA1, 0xB3, 0xAA]).as_deref(), Some("가나"));
        assert_eq!(decode(&[0xFF, 0xFF, 0xFF]), None);
    }

    #[test]
    fn note_of_skips_what_the_old_screen_skipped() {
        assert_eq!(note_of(&up("a.md", "", b"# T\n\nbody"), "a.md"), Ok("T\nbody".into()));
        assert_eq!(note_of(&up("a.log", "text/plain", b"x"), "a.log"), Ok("a.log\nx".into()));
        assert_eq!(note_of(&up("a.md", "", b"# T"), "a.md"), Ok("T".into()));
        assert_eq!(note_of(&up("a.png", "image/png", b"x"), "a.png"), Err("not_text"));
        assert_eq!(note_of(&up("a.md", "", &vec![b'a'; FILE_BYTES_MAX + 1]), "a.md"), Err("too_long"));
        assert_eq!(note_of(&up("a.md", "", &vec![b'a'; CHARS_MAX + 1]), "a.md"), Err("too_long"));
        assert_eq!(note_of(&up("a.md", "", &[0xFF, 0xFE, 0xFF]), "a.md"), Err("unreadable"));
        assert_eq!(clean_name("C:\\글\\a\u{200b}.md"), "a.md");
        assert_eq!(file_title(&format!("{}.md", "가".repeat(TITLE_MAX + 5))).chars().count(), TITLE_MAX);
    }

    /// 옛 화면 edit.js 의 `ilog`·`irid` 를 크로미움에서 그대로 돌려 얻은 열쇠(2026-12-29)와 같다.
    #[test]
    fn keys_match_the_old_screen() {
        let key = |name: &str, raw: &str, tags: &[&str]| {
            let (t, b) = shape(name, raw);
            key_of(&log_of(&t, &b), &tags.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>())
        };
        let raw = "---\r\ntags: [a, b]\r\ndate: 2026-12-01\r\n---\r\n# 주간 \"회의\" ##\r\n\r\n- 첫째 \\ 둘째\r\n\t들여쓴 줄\u{200b}\r\n";
        assert_eq!(key("회의 메모.md", raw, &["업무", "회의"]), "c6963526e71922dae929e52d99219579");
        assert_eq!(key("그냥 글.txt", "\u{feff}첫 줄\n둘째 줄\n", &[]), "1874dc852f9d9df94c6b24140e6964a0");
        assert_eq!(key("a.md", "# 제목만\n", &["x"]), "ece152f8bf8681e2f2feb8ae220e6cff");
        let mut j = String::new();
        js_str(&mut j, "\u{1}\u{8}\u{c}\u{1f}\u{7f}\u{2028}");
        assert_eq!(j, "\"\\u0001\\b\\f\\u001f\u{7f}\u{2028}\"");
    }

    #[test]
    fn old_note_splits_like_the_old_server() {
        let tags = ["  e\u{301} ".to_owned()];
        assert_eq!(old_note("제목\n\n본문 ", &tags), ("제목\n\n본문".into(), "제목".into(), "본문".into(), vec!["\u{e9}".into()]));
        assert_eq!(old_note("제목만", &[]), ("제목만".into(), "제목만".into(), "".into(), vec![]));
        let long = format!("{}\n글", "가".repeat(LOG_TITLE + 1));
        let (_, title, body, _) = old_note(&long, &[]);
        assert_eq!((title.chars().count(), title.ends_with("..."), body), (LOG_TITLE, true, long.clone()));
    }
}
