//! 원고 화면(모듈 manuscript, 2026-12-28 옛 화면 `/write` 에서 첫 묶음을 옮김)의 내용. HTML 은 `parts::ms`, .md·.json 은 여기다.
//!
//! 세 화면이다: 원고 목록(`/write`), 차례(`/write/<원고>`), 글 하나(`/write/<원고>/<글>`). 주소는 옛 화면과 같다.
//! 차례는 API `GET /ms/tree` 의 나무 차례 그대로이고 시트(인물, 장소 같은 자료)와 그 아래, 휴지통의 글과 그 아래는 뺀다.
//! 이어 보기는 `ms_read`, 자료집과 자료 칸은 `ms_lib` 이다(2026-12-29). 스냅샷, 휴지통, 찾아 바꾸기, 진행표, 봇 제안은 아직 옛 화면이다(`/old`).
//!
//! 나무를 다루는 일(보이는 글, 옮길 곳, 다음 회차 번호)은 여기 있는 함수가 맡는다. 화면이 보인 옮길 곳과 쓰기(`ms_write`)가
//! 받는 옮길 곳이 같은 함수에서 나온다. API 의 옮기기(`/ms/move`)는 글을 제 아래로 옮기는 것을 막지 않으니 여기서 막는다.

use engram_core::json::Value;

use crate::doc::{Act, act_value, inline, opt_value};
use crate::ledger::{get, id, n, s, won};
use crate::role;
use crate::words;

/// 원고 글이 아닌 역할(시트). 차례와 파일에 넣지 않는다(옛 화면과 같다).
pub const SHEETS: [&str; 5] = ["character", "place", "item", "lore", "collection"];
/// 아래에 글을 담는 역할. 옛 글의 폴더(`folder`)도 장으로 본다.
pub const HOLDERS: [&str; 2] = ["chapter", "folder"];
/// 화면에서 새로 만드는 역할.
pub const NEW_ROLES: [&str; 3] = ["scene", "chapter", "episode"];
/// 진행(`props.scene_status`)의 값. 이 차례로 고른다.
pub const STATUSES: [&str; 4] = ["구상", "초고", "수정", "완성"];
/// 원고에 넣기(`props.include`)의 값.
pub const INCLUDE_IN: &str = "포함";
pub const INCLUDE_OUT: &str = "제외";
/// 본문 한도(옛 화면 NOTE_MAX 와 같다)와 줄거리 한도(옛 화면 SUMMARY_MAX).
pub const BODY_MAX: usize = 40_000;
pub const SYNOPSIS_MAX: usize = 2000;
/// 원고 글 제목 한도. 옛 화면(`edits::check::TITLE_MAX`)과 같은 200자다.
pub const TITLE_MAX: usize = 200;
/// 파일로 받기 형식(`engram-compile`): (값, 단추 글자).
pub const FORMATS: [(&str, &str); 5] = [("txt", "TXT"), ("docx", "DOCX"), ("hwpx", "HWPX"), ("pdf", "PDF"), ("epub", "EPUB")];
/// 옮길 곳의 「맨 뒤」 값.
pub const END: &str = "end";

// --- 나무 ---

fn depth(r: &Value) -> i128 {
    n(r, "depth").max(1)
}

pub fn role_of(r: &Value) -> &str {
    s(r, "role")
}

pub fn is_sheet(r: &Value) -> bool {
    SHEETS.contains(&role_of(r))
}

pub fn is_holder(r: &Value) -> bool {
    HOLDERS.contains(&role_of(r))
}

/// 차례에 보이는 글. 시트와 휴지통의 글은 그 아래까지 뺀다.
pub fn visible(rows: &[Value]) -> Vec<&Value> {
    let (mut out, mut skip) = (Vec::new(), None::<i128>);
    for r in rows {
        let d = depth(r);
        if skip.is_some_and(|x| d > x) {
            continue;
        }
        skip = None;
        if is_sheet(r) || s(r, "status") == "cancelled" {
            skip = Some(d);
            continue;
        }
        out.push(r);
    }
    out
}

/// 휴지통의 글(그 아래 글은 빼고 휴지통에 보낸 글만). 시트 아래는 보지 않는다. 차례 순서 그대로다.
pub fn trashed(rows: &[Value]) -> Vec<&Value> {
    let (mut out, mut skip) = (Vec::new(), None::<i128>);
    for r in rows {
        let d = depth(r);
        if skip.is_some_and(|x| d > x) {
            continue;
        }
        skip = None;
        let gone = s(r, "status") == "cancelled";
        if is_sheet(r) || gone {
            skip = Some(d);
        }
        if gone && !is_sheet(r) {
            out.push(r);
        }
    }
    out
}

/// 그 글과 그 아래 글의 번호(나무 차례). 그런 글이 없으면 빈 목록.
pub fn below(rows: &[Value], at: &str) -> Vec<String> {
    let Some(from) = rows.iter().position(|r| id(r, "id") == at) else { return Vec::new() };
    let top = depth(&rows[from]);
    std::iter::once(&rows[from]).chain(rows[from + 1..].iter().take_while(|r| depth(r) > top)).map(|r| id(r, "id")).collect()
}

/// 회차 번호(`props.episode_no`, 수나 수 글자).
pub fn episode_no(r: &Value) -> Option<i128> {
    let v = id(r, "episode_no");
    v.parse::<i128>().ok().filter(|x| *x > 0)
}

/// 제목 줄. 회차는 「3화 제목」이고, 제목이 이미 그 번호로 시작하면 한 번만 적는다(옛 화면, 파일로 받기와 같다).
pub fn heading(r: &Value) -> String {
    let title = s(r, "title").trim();
    match episode_no(r).filter(|_| role_of(r) == "episode") {
        Some(no) => {
            let word = words::ms_episode(no);
            if title.starts_with(&word) { title.to_owned() } else { format!("{word} {title}").trim().to_owned() }
        }
        None => title.to_owned(),
    }
}

/// 새 회차 번호: 원고 안 회차 번호 가운데 가장 큰 것 다음(옛 화면과 같다). 휴지통의 글도 센다(번호가 겹치지 않게).
pub fn next_episode(rows: &[Value]) -> i128 {
    rows.iter().filter_map(episode_no).max().unwrap_or(0) + 1
}

/// 옮길 곳 하나(`<부모>-<이 글 앞>` 또는 `<부모>-end`).
pub fn slot(parent: &str, before: Option<&str>) -> String {
    format!("{parent}-{}", before.unwrap_or(END))
}

/// 차례에 보이는 이 부모 바로 아래 글(나무 차례).
fn kids<'a>(vis: &[&'a Value], parent: &str) -> Vec<&'a Value> {
    vis.iter().copied().filter(|r| id(r, "parent") == parent).collect()
}

/// 글을 옮길 수 있는 곳: (값, 이름). 원고 맨 위와 장마다 그 아래 글 앞과 맨 뒤다. 글 자신과 그 아래로는 옮기지 못한다.
/// `book` 은 (원고 번호, 원고 제목)이다.
pub fn slots(rows: &[Value], book: (&str, &str), at: &str) -> Vec<(String, String)> {
    let vis = visible(rows);
    let banned = below(rows, at);
    let mut parents: Vec<(String, String)> = vec![(book.0.to_owned(), book.1.to_owned())];
    parents.extend(vis.iter().filter(|r| is_holder(r) && !banned.contains(&id(r, "id"))).map(|r| (id(r, "id"), heading(r))));
    let mut out = Vec::new();
    for (p, title) in &parents {
        for k in kids(&vis, p).into_iter().filter(|k| id(k, "id") != at) {
            out.push((slot(p, Some(&id(k, "id"))), words::ms_before(&heading(k))));
        }
        out.push((slot(p, None), words::ms_end(title)));
    }
    out
}

/// 글의 지금 자리와 앞으로, 뒤로 옮길 곳(같은 부모 안). 첫 글이면 앞으로가, 끝 글이면 뒤로가 없다.
pub struct Near {
    pub here: String,
    pub up: Option<String>,
    pub down: Option<String>,
}

pub fn near(rows: &[Value], at: &str) -> Option<Near> {
    let vis = visible(rows);
    let me = vis.iter().find(|r| id(r, "id") == at)?;
    let parent = id(me, "parent");
    let sib = kids(&vis, &parent);
    let i = sib.iter().position(|r| id(r, "id") == at)?;
    let after = |k: usize| slot(&parent, sib.get(k).map(|r| id(r, "id")).as_deref());
    Some(Near {
        here: after(i + 1),
        up: (i > 0).then(|| slot(&parent, Some(&id(sib[i - 1], "id")))),
        down: (i + 1 < sib.len()).then(|| after(i + 2)),
    })
}

/// 받은 옮길 곳(`<부모>-<앞 글|end>`)을 읽는다. 화면이 보이는 곳([`slots`])만 받는다: (부모, 이 글 앞).
pub fn read_slot(rows: &[Value], book: &str, at: &str, to: &str) -> Option<(String, Option<String>)> {
    let (p, b) = to.split_once('-')?;
    let vis = visible(rows);
    if !vis.iter().any(|r| id(r, "id") == at) {
        return None;
    }
    let banned = below(rows, at);
    let parent_ok = p == book || vis.iter().any(|r| id(r, "id") == p && is_holder(r) && !banned.iter().any(|x| x == p));
    if !parent_ok {
        return None;
    }
    if b == END {
        return Some((p.to_owned(), None));
    }
    let sib_ok = b != at && kids(&vis, p).iter().any(|r| id(r, "id") == b);
    sib_ok.then(|| (p.to_owned(), Some(b.to_owned())))
}

/// 새 글을 넣을 곳: 원고 맨 위와 장마다. (값, 이름)
pub fn places(rows: &[Value], book: (&str, &str)) -> Vec<(String, String)> {
    std::iter::once((book.0.to_owned(), book.1.to_owned()))
        .chain(visible(rows).into_iter().filter(|r| is_holder(r)).map(|r| (id(r, "id"), heading(r))))
        .collect()
}

/// 새 글의 기본: 마지막 장이 있으면 그 아래 장면, 없으면 원고 맨 위의 장. 회차가 있는 원고는 회차를 원고 맨 위에.
/// 옛 화면의 「새 글」 기본과 같다(회차가 있으면 회차, 장 안이면 장면, 맨 위면 장).
pub fn add_default(rows: &[Value], book: &str) -> (&'static str, String) {
    let vis = visible(rows);
    if vis.iter().any(|r| role_of(r) == "episode") {
        return ("episode", book.to_owned());
    }
    match vis.iter().rev().find(|r| is_holder(r)) {
        Some(ch) => ("scene", id(ch, "id")),
        None => ("chapter", book.to_owned()),
    }
}

// --- 화면 ---

/// 원고 목록의 줄 하나.
#[derive(Clone, Debug)]
pub struct BookRow {
    pub id: String,
    pub title: String,
    pub href: String,
    pub meta: Vec<String>,
}

/// 차례의 줄 하나.
#[derive(Clone, Debug)]
pub struct Line {
    pub id: String,
    pub title: String,
    pub href: String,
    /// 원고 바로 아래가 0 이다.
    pub depth: usize,
    pub role: String,
    /// 장(아래에 글을 담는 것). 굵게 보인다.
    pub head: bool,
    pub meta: Vec<String>,
    /// 원고에서 뺀 글(「제외」, 예외 상태라 배지).
    pub out: bool,
    /// 넓은 화면 두 칸에서 오른쪽에 열린 글.
    pub sel: bool,
}

/// 파일로 받기 링크 하나.
#[derive(Clone, Debug)]
pub struct FileLink {
    pub code: &'static str,
    pub label: &'static str,
    pub href: String,
}

pub fn files(book: &str, at: Option<&str>) -> Vec<FileLink> {
    FORMATS
        .iter()
        .map(|(code, label)| FileLink {
            code,
            label,
            href: match at {
                Some(a) => format!("{}?format={code}&at={a}", export_path(book)),
                None => format!("{}?format={code}", export_path(book)),
            },
        })
        .collect()
}

pub fn book_path(book: &str) -> String {
    format!("{}/{book}", crate::views::ms::PATH)
}

pub fn piece_path(book: &str, at: &str) -> String {
    format!("{}/{book}/{at}", crate::views::ms::PATH)
}

pub fn export_path(book: &str) -> String {
    format!("{}/{book}/export", crate::views::ms::PATH)
}

/// 새 글 넣기 양식.
#[derive(Clone, Debug)]
pub struct AddForm {
    pub act: Act,
    /// 다시 눌러도 하나만 생기게 하는 열쇠.
    pub key: String,
    pub kind: &'static str,
    pub place: String,
    pub places: Vec<(String, String)>,
    /// 다시 그릴 때 친 제목.
    pub title: String,
}

#[derive(Clone, Debug)]
pub struct Toc {
    pub lines: Vec<Line>,
    /// 원고에 넣는 글 수와 글자 수(공백 포함).
    pub pieces: usize,
    pub chars: i128,
    pub add: Option<AddForm>,
    pub files: Vec<FileLink>,
    /// 이어 보기(원고 전체).
    pub read: String,
    /// 자료집 칸(이은 자료집, 원고 안 시트, 자료집 연결).
    pub lib: Option<crate::ms_lib::BookLib>,
    /// 휴지통의 글(차례 아래 접어 둔다). 줄을 누르면 그 글에서 되살린다.
    pub trash: Vec<Line>,
}

/// 글 고치기 양식.
#[derive(Clone, Debug)]
pub struct Edit {
    pub act: Act,
    pub title: String,
    pub synopsis: String,
    pub status: String,
    pub include: String,
    /// 본문. 본문을 고치지 못하는 글이면 없다(그 까닭은 `Piece::locked`).
    pub body: Option<String>,
}

/// 옮기기: 앞으로, 뒤로 단추와 옮길 곳 고르기.
#[derive(Clone, Debug)]
pub struct Move {
    pub up: Option<Act>,
    pub down: Option<Act>,
    pub to: Act,
    pub here: String,
    pub slots: Vec<(String, String)>,
}

/// 앞 글이나 다음 글(주소, 제목).
pub type Hop = Option<(String, String)>;

#[derive(Clone, Debug)]
pub struct Piece {
    pub id: String,
    pub title: String,
    pub role: String,
    pub version: String,
    /// 머리 둘째 줄(종류, 글자 수). 진행은 따로 둔다: 고치기 양식이 보이면 양식에 있어 머리에 다시 적지 않는다.
    pub meta: Vec<String>,
    pub status: String,
    pub synopsis: String,
    pub body: String,
    pub out: bool,
    pub prev: Hop,
    pub next: Hop,
    pub edit: Option<Edit>,
    pub moving: Option<Move>,
    /// 본문을 여기서 고치지 못하는 까닭(너무 길다, 다 읽지 못했다). 알림 코드다.
    pub locked: Option<&'static str>,
    pub files: Vec<FileLink>,
    /// 시트(인물, 장소 같은 자료). 고치기는 제목과 본문뿐이고 옮기기, 파일, 자료 칸이 없다.
    pub sheet: bool,
    /// 여기부터 이어 보기(원고에 넣는 글만).
    pub read: Option<String>,
    /// 자료 칸(이 글에 연결한 시트와 자료 연결).
    pub lib: Option<crate::ms_lib::PieceLib>,
    /// 이 글의 스냅샷 화면(원고 글이고 장이 아니거나 본문이 있을 때).
    pub snaps: Option<String>,
    /// 휴지통에 있다(그 아래 글도 차례에서 숨는다).
    pub gone: bool,
    /// 휴지통으로 보내기, 휴지통에 있으면 되살리기(사람만). 지우지는 않는다.
    pub trash: Option<Act>,
}

#[derive(Clone, Debug)]
pub enum Page {
    Books { rows: Vec<BookRow>, kept: Vec<BookRow>, shelves: Vec<BookRow> },
    Toc(Box<Toc>),
    Piece(Box<Piece>),
    Read(Box<crate::ms_read::Reading>),
    Shelf(Box<crate::ms_lib::ShelfView>),
    Snaps(Box<crate::ms_snap::SnapView>),
}

#[derive(Clone, Debug)]
pub struct MsView {
    /// (원고 번호, 제목, 차례 주소). 원고 목록이면 없다.
    pub book: Option<(String, String, String)>,
    pub page: Page,
    /// 옛 화면에만 있는 원고 기능(이름, 옛 화면 주소).
    pub old: Vec<(&'static str, String)>,
}

impl MsView {
    pub fn acts(&self) -> Vec<&Act> {
        match &self.page {
            Page::Books { .. } | Page::Read(_) => Vec::new(),
            Page::Toc(t) => t.add.iter().map(|a| &a.act).chain(t.lib.iter().filter_map(|l| l.act.as_ref())).collect(),
            Page::Piece(p) => {
                let mut out: Vec<&Act> = p.edit.iter().map(|e| &e.act).collect();
                if let Some(m) = &p.moving {
                    out.extend(m.up.iter().chain(m.down.iter()));
                    out.push(&m.to);
                }
                out.extend(p.lib.iter().filter_map(|l| l.act.as_ref()));
                out.extend(p.trash.iter());
                out
            }
            Page::Shelf(v) => v.add.iter().map(|a| &a.act).collect(),
            Page::Snaps(v) => v.acts(),
        }
    }
}

/// 차례 줄의 둘째 줄: 진행, 글자 수(목표가 있으면 함께).
pub fn line_meta(r: &Value) -> Vec<String> {
    let st = s(r, "scene_status");
    (!st.is_empty()).then(|| st.to_owned()).into_iter().chain(chars_meta(r)).collect()
}

/// 글자 수(목표가 있으면 「N / 목표자」). 장은 제 본문만 센다(API 의 `chars_sp`).
pub fn chars_meta(r: &Value) -> Option<String> {
    let chars = n(r, "chars_sp");
    let target = n(r, "target_chars");
    (chars > 0 || target > 0).then(|| if target > 0 { words::ms_chars_of(&won(chars), &won(target)) } else { words::ms_chars(&won(chars)) })
}

pub fn is_out(r: &Value) -> bool {
    s(r, "include") == INCLUDE_OUT
}

/// 나무 줄에서 차례 줄로.
pub fn line(book: &str, r: &Value) -> Line {
    let at = id(r, "id");
    Line {
        href: piece_path(book, &at),
        title: heading(r),
        depth: (depth(r) - 1).max(0) as usize,
        role: role_of(r).to_owned(),
        head: is_holder(r),
        meta: line_meta(r),
        out: is_out(r),
        sel: false,
        id: at,
    }
}

/// 원고에 넣는 글 수(장면과 회차)와 글자 수(세는 글 전부).
pub fn count(rows: &[Value]) -> (usize, i128) {
    let vis = visible(rows);
    let counted = |r: &&&Value| matches!(get(r, "counted"), Some(Value::Bool(true)));
    let pieces = vis.iter().filter(counted).filter(|r| matches!(role_of(r), "scene" | "episode" | "")).count();
    let chars = vis.iter().filter(counted).map(|r| n(r, "chars_sp")).sum();
    (pieces, chars)
}

// --- .json ---

fn files_json(f: &[FileLink]) -> Value {
    Value::List(f.iter().map(|x| Value::dict([("format", Value::str(x.code)), ("href", Value::str(&x.href))])).collect())
}

fn pairs_json(v: &[(String, String)]) -> Value {
    Value::List(v.iter().map(|(a, b)| Value::dict([("value", Value::str(a)), ("label", Value::str(b))])).collect())
}

fn strs(v: &[String]) -> Value {
    Value::List(v.iter().map(Value::str).collect())
}

fn book_json(r: &BookRow) -> Value {
    Value::dict([("id", Value::str(&r.id)), ("title", Value::str(&r.title)), ("href", Value::str(&r.href)), ("meta", strs(&r.meta))])
}

fn link_json(v: Option<&(String, String)>) -> Value {
    v.map_or(Value::Null, |(h, t)| Value::dict([("href", Value::str(h)), ("title", Value::str(t))]))
}

pub fn to_json(v: &MsView) -> Value {
    let book = v
        .book
        .as_ref()
        .map_or(Value::Null, |(i, t, h)| Value::dict([("id", Value::str(i)), ("title", Value::str(t)), ("href", Value::str(h))]));
    let page = match &v.page {
        Page::Books { rows, kept, shelves } => Value::dict([
            ("kind", Value::str("books")),
            ("books", Value::List(rows.iter().map(book_json).collect())),
            ("kept", Value::List(kept.iter().map(book_json).collect())),
            ("shelves", Value::List(shelves.iter().map(book_json).collect())),
        ]),
        Page::Read(r) => crate::ms_read::to_json(r),
        Page::Shelf(x) => crate::ms_lib::shelf_json(x),
        Page::Snaps(x) => crate::ms_snap::to_json(x),
        Page::Toc(t) => Value::dict([
            ("kind", Value::str("toc")),
            ("pieces", Value::int(t.pieces as i128)),
            ("chars", Value::int(t.chars)),
            (
                "lines",
                Value::List(
                    t.lines
                        .iter()
                        .map(|l| {
                            Value::dict([
                                ("id", Value::str(&l.id)),
                                ("title", Value::str(&l.title)),
                                ("href", Value::str(&l.href)),
                                ("depth", Value::int(l.depth as i128)),
                                ("role", Value::str(&l.role)),
                                ("meta", strs(&l.meta)),
                                ("excluded", Value::Bool(l.out)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "add",
                t.add.as_ref().map_or(Value::Null, |a| {
                    Value::dict([
                        ("act", act_value(&a.act)),
                        ("kinds", Value::List(NEW_ROLES.iter().map(|r| Value::str(*r)).collect())),
                        ("kind", Value::str(a.kind)),
                        ("place", Value::str(&a.place)),
                        ("places", pairs_json(&a.places)),
                    ])
                }),
            ),
            ("files", files_json(&t.files)),
            ("read", Value::str(&t.read)),
            ("library", t.lib.as_ref().map_or(Value::Null, crate::ms_lib::book_json)),
            (
                "trash",
                Value::List(
                    t.trash
                        .iter()
                        .map(|l| {
                            Value::dict([
                                ("id", Value::str(&l.id)),
                                ("title", Value::str(&l.title)),
                                ("href", Value::str(&l.href)),
                                ("role", Value::str(&l.role)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
        Page::Piece(p) => Value::dict([
            ("kind", Value::str("piece")),
            ("id", Value::str(&p.id)),
            ("title", Value::str(&p.title)),
            ("role", Value::str(&p.role)),
            ("version", Value::str(&p.version)),
            ("meta", strs(&p.meta)),
            ("status", Value::str(&p.status)),
            ("synopsis", Value::str(&p.synopsis)),
            ("excluded", Value::Bool(p.out)),
            ("body", Value::str(&p.body)),
            ("prev", link_json(p.prev.as_ref())),
            ("next", link_json(p.next.as_ref())),
            ("locked", opt_value(p.locked)),
            ("edit", p.edit.as_ref().map_or(Value::Null, |e| act_value(&e.act))),
            (
                "move",
                p.moving.as_ref().map_or(Value::Null, |m| {
                    Value::dict([("act", act_value(&m.to)), ("here", Value::str(&m.here)), ("slots", pairs_json(&m.slots))])
                }),
            ),
            ("files", files_json(&p.files)),
            ("sheet", Value::Bool(p.sheet)),
            ("read", opt_value(p.read.as_deref())),
            ("snapshots", opt_value(p.snaps.as_deref())),
            ("library", p.lib.as_ref().map_or(Value::Null, crate::ms_lib::piece_json)),
            ("in_trash", Value::Bool(p.gone)),
            ("trash", p.trash.as_ref().map_or(Value::Null, act_value)),
        ]),
    };
    Value::dict([
        ("role", Value::str(role::MS)),
        ("book", book),
        ("page", page),
        ("old", Value::List(v.old.iter().map(|(t, h)| Value::dict([("label", Value::str(*t)), ("href", Value::str(h))])).collect())),
    ])
}

// --- .md ---

fn files_md(out: &mut String, title: &str, f: &[FileLink]) {
    if !f.is_empty() {
        let all: Vec<String> = f.iter().map(|x| format!("[{}]({})", x.label, x.href)).collect();
        out.push_str(&format!("## {title}\n\n{}\n\n", all.join(" | ")));
    }
}

fn book_md(out: &mut String, r: &BookRow) {
    let mut cells = vec![format!("[{}]({}.md)", inline(&r.title), r.href)];
    cells.extend(r.meta.iter().map(|m| inline(m)));
    out.push_str(&format!("- {}\n", cells.join(" | ")));
}

pub fn to_md(v: &MsView) -> String {
    let mut out = String::new();
    match &v.page {
        Page::Books { rows, kept, shelves } => {
            if rows.is_empty() && kept.is_empty() {
                out.push_str(&format!("{}\n\n", words::MS_EMPTY));
            }
            rows.iter().for_each(|r| book_md(&mut out, r));
            if !kept.is_empty() {
                out.push_str(&format!("\n## {}\n\n", words::MS_KEPT));
                kept.iter().for_each(|r| book_md(&mut out, r));
            }
            if !shelves.is_empty() {
                out.push_str(&format!("\n## {}\n\n", words::MS_SHELVES));
                shelves.iter().for_each(|r| book_md(&mut out, r));
            }
            out.push('\n');
        }
        Page::Read(r) => out.push_str(&crate::ms_read::to_md(r)),
        Page::Shelf(x) => crate::ms_lib::shelf_md(&mut out, x),
        Page::Snaps(x) => crate::ms_snap::to_md(&mut out, x),
        Page::Toc(t) => {
            out.push_str(&format!("## {} ({})\n\n", words::MS_TOC, words::ms_count(t.pieces, &won(t.chars))));
            if t.lines.is_empty() {
                out.push_str(&format!("{}\n", words::MS_TOC_EMPTY));
            }
            for l in &t.lines {
                let mut cells = vec![format!("[{}]({}.md)", inline(&l.title), l.href)];
                cells.extend(l.meta.iter().map(|m| inline(m)));
                if l.out {
                    cells.push(format!("**{}**", words::MS_OUT));
                }
                out.push_str(&format!("{}- {}\n", "  ".repeat(l.depth), cells.join(" | ")));
            }
            out.push('\n');
            if let Some(a) = &t.add {
                out.push_str(&format!("## {}\n\n", words::MS_ADD));
                out.push_str(&crate::doc::act_line(&a.act));
                out.push_str(&format!("- title, kind ({}), parent ({}), key\n\n", NEW_ROLES.join(", "), words::MS_F_WHERE));
            }
            out.push_str(&format!("[{}]({})\n\n", words::MS_READ, t.read));
            if let Some(l) = &t.lib {
                crate::ms_lib::book_md(&mut out, l);
            }
            if !t.trash.is_empty() {
                out.push_str(&format!("## {} ({})\n\n", words::MS_TRASH, t.trash.len()));
                for l in &t.trash {
                    out.push_str(&format!("- [{}]({}.md)\n", inline(&l.title), l.href));
                }
                out.push('\n');
            }
            files_md(&mut out, words::MS_FILES, &t.files);
        }
        Page::Piece(p) => {
            let mut head = p.meta.iter().map(|m| inline(m)).collect::<Vec<_>>();
            if !p.status.is_empty() {
                head.insert(0, inline(&p.status));
            }
            head.insert(0, format!("v{}", p.version));
            if p.out {
                head.push(format!("**{}**", words::MS_OUT));
            }
            if p.gone {
                head.push(format!("**{}**", words::MS_IN_TRASH));
            }
            out.push_str(&format!("{}\n\n", head.join(" | ")));
            let nav: Vec<String> = [(words::MS_PREV, &p.prev), (words::MS_NEXT, &p.next)]
                .iter()
                .filter_map(|(w, x)| x.as_ref().map(|(h, t)| format!("{w}: [{}]({h}.md)", inline(t))))
                .collect();
            if !nav.is_empty() {
                out.push_str(&format!("{}\n\n", nav.join(" | ")));
            }
            if !p.synopsis.is_empty() {
                out.push_str(&format!("> {}\n\n", inline(&p.synopsis)));
            }
            out.push_str(&p.body.replace("\r\n", "\n"));
            out.push_str("\n\n");
            if let Some(why) = p.locked {
                out.push_str(&format!("> {}\n\n", words::ms_say(why)));
            }
            if let Some(e) = &p.edit {
                out.push_str(&format!("## {}\n\n", words::MS_EDIT));
                out.push_str(&crate::doc::act_line(&e.act));
                out.push_str("- v, title, synopsis, scene_status, include, body\n\n");
            }
            if let Some(m) = &p.moving {
                out.push_str(&format!("## {}\n\n", words::MS_MOVE));
                out.push_str(&crate::doc::act_line(&m.to));
                let all: Vec<String> = m.slots.iter().map(|(v, l)| format!("`{v}` {}", inline(l))).collect();
                out.push_str(&format!("- to: {}\n\n", all.join(", ")));
            }
            if let Some(h) = &p.read {
                out.push_str(&format!("[{}]({h})\n\n", words::MS_READ_HERE));
            }
            if let Some(h) = &p.snaps {
                out.push_str(&format!("[{}]({h}.md)\n\n", words::MS_SNAPS));
            }
            if let Some(l) = &p.lib {
                crate::ms_lib::piece_md(&mut out, l);
            }
            if let Some(a) = &p.trash {
                out.push_str(&crate::doc::act_line(a));
                out.push('\n');
            }
            files_md(&mut out, words::MS_FILES_ONE, &p.files);
        }
    }
    if !v.old.is_empty() {
        let all: Vec<String> = v.old.iter().map(|(t, h)| format!("[{t}]({h})")).collect();
        out.push_str(&format!("{}: {}\n\n", words::MS_OLD, all.join(" | ")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(at: &str, parent: &str, d: i128, role: &str, title: &str) -> Value {
        Value::dict([
            ("id", Value::Int(at.into())),
            ("parent", Value::Int(parent.into())),
            ("depth", Value::int(d)),
            ("role", Value::str(role)),
            ("title", Value::str(title)),
            ("status", Value::str("active")),
            ("counted", Value::Bool(true)),
            ("chars_sp", Value::int(100)),
        ])
    }

    /// 원고 1 아래: 장 10(장면 11, 12), 인물 시트 20(그 아래 21), 장 30(장면 31), 휴지통 장면 40.
    fn tree() -> Vec<Value> {
        let mut gone = row("40", "1", 1, "scene", "버린 장면");
        if let Value::Dict(m) = &mut gone {
            m.insert("status".into(), Value::str("cancelled"));
        }
        vec![
            row("10", "1", 1, "chapter", "첫째 장"),
            row("11", "10", 2, "scene", "가"),
            row("12", "10", 2, "scene", "나"),
            row("20", "1", 1, "character", "인물"),
            row("21", "20", 2, "scene", "인물 메모"),
            row("30", "1", 1, "chapter", "둘째 장"),
            row("31", "30", 2, "scene", "다"),
            gone,
        ]
    }

    fn ids(v: &[&Value]) -> Vec<String> {
        v.iter().map(|r| id(r, "id")).collect()
    }

    #[test]
    fn visible_drops_sheets_and_trash_with_what_is_under() {
        let t = tree();
        assert_eq!(ids(&visible(&t)), ["10", "11", "12", "30", "31"]);
        assert_eq!(below(&t, "10"), ["10", "11", "12"]);
        assert_eq!(below(&t, "11"), ["11"]);
        assert!(below(&t, "99").is_empty());
        assert_eq!(count(&t), (3, 500));
    }

    #[test]
    fn moving_never_goes_under_itself_or_into_sheets() {
        let t = tree();
        let to = slots(&t, ("1", "원고"), "10");
        let vals: Vec<&str> = to.iter().map(|(v, _)| v.as_str()).collect();
        // 장 10 은 제 아래(10)로 못 가고, 시트 20 은 넣을 곳이 아니다
        assert_eq!(vals, ["1-30", "1-end", "30-31", "30-end"]);
        assert_eq!(read_slot(&t, "1", "10", "30-end"), Some(("30".into(), None)));
        assert_eq!(read_slot(&t, "1", "10", "10-end"), None);
        assert_eq!(read_slot(&t, "1", "11", "10-12"), Some(("10".into(), Some("12".into()))));
        assert_eq!(read_slot(&t, "1", "11", "10-11"), None);
        assert_eq!(read_slot(&t, "1", "11", "20-end"), None, "시트 아래로는 옮기지 않는다");
        assert_eq!(read_slot(&t, "1", "11", "30-12"), None, "앞 글은 그 부모의 아이여야 한다");
        assert_eq!(read_slot(&t, "1", "21", "1-end"), None, "시트 아래 글은 여기서 옮기지 않는다");
        assert_eq!(read_slot(&t, "1", "11", "x"), None);
        assert_eq!(read_slot(&t, "1", "11", "99-end"), None);
    }

    #[test]
    fn up_and_down_stay_with_the_same_parent() {
        let t = tree();
        let a = near(&t, "11").unwrap();
        assert_eq!((a.here.as_str(), a.up.as_deref(), a.down.as_deref()), ("10-12", None, Some("10-end")));
        let b = near(&t, "12").unwrap();
        assert_eq!((b.here.as_str(), b.up.as_deref(), b.down.as_deref()), ("10-end", Some("10-11"), None));
        let c = near(&t, "10").unwrap();
        assert_eq!((c.up.as_deref(), c.down.as_deref()), (None, Some("1-end")));
        assert!(near(&t, "21").is_none());
    }

    #[test]
    fn new_pieces_follow_the_old_defaults() {
        let t = tree();
        assert_eq!(add_default(&t, "1"), ("scene", "30".to_owned()));
        assert_eq!(add_default(&[], "1"), ("chapter", "1".to_owned()));
        let mut e = row("50", "1", 1, "episode", "3화 시작");
        if let Value::Dict(m) = &mut e {
            m.insert("episode_no".into(), Value::int(3));
        }
        let eps = vec![e.clone()];
        assert_eq!(add_default(&eps, "1"), ("episode", "1".to_owned()));
        assert_eq!(next_episode(&eps), 4);
        assert_eq!(next_episode(&t), 1);
        assert_eq!(heading(&e), "3화 시작", "번호로 시작하는 제목은 번호를 한 번만");
        if let Value::Dict(m) = &mut e {
            m.insert("title".into(), Value::str("시작"));
        }
        assert_eq!(heading(&e), "3화 시작");
        assert_eq!(places(&t, ("1", "원고")).len(), 3);
    }
}
