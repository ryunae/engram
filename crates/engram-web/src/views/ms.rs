//! 원고 화면 읽기(모듈 manuscript, 2026-12-28 옛 화면 `/write` 에서 첫 묶음을 옮김). 주소는 옛 화면과 같다.
//!
//! - 원고 목록(`/write`): `GET /projects?all=1`(틀 「원고」인 프로젝트, 보관한 원고)과 `GET /ms/books`(회차 수, 글자 수, 고친 때)를
//!   함께 읽는다. 요약을 못 읽어도 이름은 보인다. 자료집(틀 「자료집」)은 원고 아래에 따로 둔다.
//! - 차례(`/write/<원고>`): `GET /ms/tree` 와 `GET /ms/library`, `GET /projects?all=1`. 새 글 넣기(장면, 장, 회차), 이어 보기,
//!   자료집 칸(`ms_lib`), 파일로 받기가 있다. `?at=<글>` 은 그 글 화면으로, `?view=read` 는 이어 보기로 보낸다(옛 화면 주소).
//!   연 것이 자료집이면 자료집 화면(시트 목록과 시트 추가)이다.
//! - 이어 보기(`/write/<원고>/read`): `ms_read`.
//! - 스냅샷(`/write/<원고>/<글>/snapshots`): `ms_snap`. 글 화면 아래 칩으로 간다.
//! - 글 하나(`/write/<원고>/<글>`): `GET /ms/tree`, `GET /item`, `GET /ms/library` 를 함께 읽는다. 자료 칸(이 글에 연결한 시트와
//!   자료 연결)과 여기부터 이어 보기가 있다. 시트는 제목과 본문만 고친다. 고치기(제목, 줄거리, 진행, 원고에 넣기, 본문),
//!   옮기기(앞으로, 뒤로, 옮길 곳), 이 글만 파일로 받기가 있다. 본문은 다섯 쪽(4만 자)까지 이어 붙여 고치고, 더 길거나 다 읽지
//!   못하면 본문만 읽기다(옛 화면에서 고친다).
//! - 파일로 받기(`/write/<원고>/export?format=&at=`)는 `ms_file` 이 맡는다.
//!
//! 누가 보는가: 설정에서 원고 모듈이 켜져 있으면 누구나 연다(읽기 범위는 API 가 정한다. 사람 기기와 이 맥 안 문은 주인 토큰,
//! 봇은 제 토큰, 확인하지 못한 기기는 토큰 없이). 쓰기(넣기, 옮기기, 고치기)는 사람만이고 동작 표가 단다(`ms_write`).
//! 지우기는 넣지 않는다(되돌릴 수 없다, 옛 화면 휴지통).

use engram_core::json::Value;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Close, Doc, ModTab, Pair, Tab, Toast, Tri, You};
use crate::guard::Caller;
use crate::icons::Icon;
use crate::ledger::{get, id, items, list, n, s, short_day, won};
use crate::ms::{self, AddForm, BookRow, Edit, Move, MsView, Page, Piece, Toc};
use crate::words;

pub const MODULE: &str = "manuscript";
pub const PATH: &str = "/write";
/// 원고 프로젝트의 틀(DB 값)과 보관 단계.
pub const BOOK_TYPE: &str = "원고";
const KEPT_STAGE: &str = "보관";
/// 원고 글의 틀(DB 값, `manuscript.note_frame()`).
pub const PIECE_TYPE: &str = "원고 글";

/// 주소로 받는 알림 코드(쓰기가 끝나거나 거절되면 이 화면들로 돌아온다).
pub const DID_CODES: &[&str] = &[
    "ms_added",
    "ms_saved",
    "ms_unchanged",
    "ms_moved",
    "ms_sheets_saved",
    "ms_shelves_saved",
    "ms_snapped",
    "ms_snap_named",
    "ms_restored",
    "trashed",
    "restored",
];
pub const SAY_CODES: &[&str] = &[
    "ms_need_title",
    "ms_bad_kind",
    "ms_bad_place",
    "ms_not_in_book",
    "ms_not_piece",
    "ms_body_long",
    "ms_body_seam",
    "ms_too_long",
    "ms_bad_sheet",
    "ms_bad_role",
    "ms_snap_gone",
    "ms_name_long",
    "in_trash",
    "not_in_trash",
    "not_trashable",
    "version_conflict",
    "not_found",
    "bad_form",
    "not_owner",
    "form_busy",
    "api_down",
    "api_timeout",
    "api_refused",
    "api_broken",
];

/// 설정에서 원고 모듈이 켜져 있다(`[modules] enabled`, 칸이 없으면 켜짐).
pub fn on(web: &Web) -> bool {
    web.cfg.modules.iter().any(|m| m.name == MODULE && m.on)
}

/// 메뉴의 원고 칸. 원고 모듈이 켜져 있고 주인 쪽(사람 기기, 이 맥 안 문)이 볼 때만 있다.
pub fn menu_tab(web: &Web, you: &You) -> Option<ModTab> {
    (on(web) && matches!(you.code, "human" | "local")).then(|| ModTab {
        name: MODULE,
        title: words::MS,
        icon: Icon::Book,
        href: PATH.to_owned(),
        warn: false,
    })
}

pub struct Ask<'a> {
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
}

/// 고치기가 거절된 뒤 다시 그릴 때 친 글.
#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub title: Option<String>,
    pub synopsis: Option<String>,
    pub status: Option<String>,
    pub include: Option<String>,
    pub body: Option<String>,
}

/// 원고 차례(`/write/{원고}`)나 글(`/write/{원고}/{글}`) 주소다. 휴지통 쓰기가 이리로 돌아온다.
pub fn is_back(b: &str) -> bool {
    let Some(rest) = b.strip_prefix(PATH).and_then(|r| r.strip_prefix('/')) else { return false };
    match rest.split_once('/') {
        Some((book, at)) => digits(book) && digits(at),
        None => digits(rest),
    }
}

pub fn digits(v: &str) -> bool {
    !v.is_empty() && v.len() <= 18 && v.bytes().all(|b| b.is_ascii_digit()) && !v.starts_with('0')
}

pub(crate) fn toast(ask: &Ask<'_>) -> Option<Toast> {
    if let Some(code) = ask.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::ms_say(code).to_owned(), warn: true, undo: None });
    }
    let code = ask.did.and_then(|c| DID_CODES.iter().find(|x| **x == c))?;
    Some(Toast { code, text: words::ms_did(code, ""), warn: false, undo: None })
}

/// 원고를 열 수 없으면 그 거절 페이지(모듈이 꺼져 있으면 없는 주소).
pub fn refused(web: &Web) -> Option<Doc> {
    (!on(web)).then(|| Doc::fail(404, "not_found", None))
}

pub(crate) fn fail(status: u16, code: &'static str, text: &str) -> Doc {
    let mut d = Doc::fail(status, code, None);
    if let Some(f) = d.fail_mut() {
        f.text = text.to_owned();
    }
    d
}

/// 원고 나무를 못 읽었다. 원고가 아니면(자료집 등) 그 글로, 없으면 없는 주소로.
pub fn tree_failed(e: &ApiFail) -> Doc {
    match e {
        ApiFail::Refused(400, w) if w == "not_manuscript" => fail(404, "not_found", words::ms_say("ms_not_book")),
        ApiFail::Refused(404, _) => Doc::fail(404, "not_found", None),
        e => {
            let (status, code) = e.status();
            Doc::fail(status, code, None)
        }
    }
}

fn old_href(web: &Web, path: &str) -> Option<String> {
    web.cfg.old_url.as_deref().map(|o| crate::views::old::href(o, path))
}

/// 옛 화면에만 있는 원고 기능으로 가는 링크(옛 화면 주소가 설정에 있을 때만).
pub(crate) fn old_links(web: &Web, book: &str, at: Option<&str>) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let whole = match at {
        Some(a) => format!("{PATH}/{book}?at={a}"),
        None => format!("{PATH}/{book}"),
    };
    if let Some(h) = old_href(web, &whole) {
        out.push((words::MS_OLD_BOOK, h));
    }
    out
}

pub(crate) fn page(who: &Caller, path: String, title: String, view: MsView, ask: &Ask<'_>) -> Doc {
    let mut d = Doc::page(path, title, Tab::Module(MODULE), You::of(who));
    d.blocks.push(Block::Ms(Box::new(view)));
    d.toast = toast(ask);
    d
}

// --- 원고 목록 ---

fn book_meta(b: Option<&Value>) -> Vec<String> {
    let Some(b) = b else { return Vec::new() };
    let mut m = Vec::new();
    let eps = n(b, "episodes");
    if eps > 0 {
        m.push(words::ms_episodes(eps));
    }
    let chars = n(b, "total_chars_sp");
    if chars > 0 {
        m.push(words::ms_chars(&won(chars)));
    }
    let at = s(b, "edited_at");
    if at.len() >= 10 {
        m.push(words::ms_edited(&short_day(&at[..10])));
    }
    m
}

pub async fn list_page(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web) {
        return d;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (projects, books) = tokio::join!(web.api.get(b.clone(), "/projects?all=1".to_owned()), web.api.get(b, "/ms/books".to_owned()));
    let projects = match projects {
        Ok(v) => v,
        Err(e) => {
            let (status, code) = e.status();
            return Doc::fail(status, code, None);
        }
    };
    // 요약은 고친 차례다. 요약에 없는 원고(요약을 못 읽었을 때 모두)는 이름만 뒤에 둔다
    let books = books.ok();
    let sums: Vec<&Value> = books.as_ref().map(|v| list(v, "items").iter().collect()).unwrap_or_default();
    let mut all: Vec<(&Value, Option<&Value>)> = items(&projects)
        .iter()
        .filter(|p| s(p, "type") == BOOK_TYPE)
        .map(|p| (p, sums.iter().copied().find(|b| id(b, "id") == id(p, "id"))))
        .collect();
    let at = |x: &Option<&Value>| x.map_or(usize::MAX, |b| sums.iter().position(|y| std::ptr::eq(*y, b)).unwrap_or(usize::MAX));
    all.sort_by_key(|(_, b)| at(b));
    let shelves = crate::ms_lib::shelf_projects(&projects, "")
        .into_iter()
        .map(|(i, name)| BookRow { href: ms::book_path(&i), title: name, meta: Vec::new(), id: i })
        .collect();
    let (mut rows, mut kept) = (Vec::new(), Vec::new());
    for (p, b) in all {
        let bid = id(p, "id");
        let row = BookRow { href: ms::book_path(&bid), title: s(p, "name").to_owned(), meta: book_meta(b), id: bid };
        if s(p, "stage") == KEPT_STAGE { kept.push(row) } else { rows.push(row) }
    }
    let old = old_href(web, PATH).map(|h| vec![(words::MS_OLD_BOOK, h)]).unwrap_or_default();
    page(who, PATH.to_owned(), words::MS.to_owned(), MsView { book: None, page: Page::Books { rows, kept, shelves }, old }, ask)
}

// --- 차례 ---

/// 새 글 넣기 양식. 다시 눌러도 하나만 생기게 열쇠를 새로 짓는다.
fn add_form(rows: &[Value], book: (&str, &str)) -> Option<AddForm> {
    let (kind, place) = ms::add_default(rows, book.0);
    Some(AddForm {
        act: Act::new(find("ms_add"), &[book.0], true)?,
        key: engram_cli::ids::uuid4().replace('-', ""),
        kind,
        place,
        places: ms::places(rows, book),
        title: String::new(),
    })
}

pub async fn toc_page(web: &Web, who: &Caller, book: &str, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web) {
        return d;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (tree, lib, projects) = tokio::join!(
        web.api.get(b.clone(), format!("/ms/tree?id={book}")),
        web.api.get(b.clone(), format!("/ms/library?id={book}")),
        web.api.get(b, "/projects?all=1".to_owned())
    );
    let tree = match tree {
        Ok(t) => t,
        Err(e) => return tree_failed(&e),
    };
    let title = get(&tree, "root").map_or("", |r| s(r, "title")).to_owned();
    let rows = list(&tree, "items");
    // 자료를 못 읽으면 자료 칸만 없다
    let lib = lib.ok().map(|l| crate::ms_lib::read_lib(&l, book, &title));
    let at_home = (book.to_owned(), title.clone(), ms::book_path(book));
    if lib.as_ref().is_some_and(|l| l.kind == crate::ms_lib::SHELF_TYPE) {
        let shelf = crate::ms_lib::shelf_view(rows, book, &title);
        let view = MsView { book: Some(at_home), page: Page::Shelf(Box::new(shelf)), old: old_links(web, book, None) };
        return page(who, ms::book_path(book), title, view, ask);
    }
    let (pieces, chars) = ms::count(rows);
    let toc = Toc {
        lines: ms::visible(rows).into_iter().map(|r| ms::line(book, r)).collect(),
        pieces,
        chars,
        add: add_form(rows, (book, &title)),
        files: ms::files(book, None),
        read: crate::ms_read::read_path(book),
        lib: lib.as_ref().and_then(|l| crate::ms_lib::book_lib(l, projects.as_ref().ok(), book)),
        trash: ms::trashed(rows).into_iter().map(|r| ms::Line { depth: 0, ..ms::line(book, r) }).collect(),
    };
    let view = MsView { book: Some(at_home), page: Page::Toc(Box::new(toc)), old: old_links(web, book, None) };
    page(who, ms::book_path(book), title, view, ask)
}

// --- 글 하나 ---

fn prop(item: &Value, k: &str) -> String {
    get(item, "props").map_or("", |p| s(p, k)).to_owned()
}

/// 앞 글과 다음 글: 차례에 보이는 글 가운데 장이 아닌 것(지금 글이 장이어도 그 자리에서 센다).
fn turn(rows: &[Value], book: &str, at: &str) -> (ms::Hop, ms::Hop) {
    let seq: Vec<&Value> = ms::visible(rows).into_iter().filter(|r| !ms::is_holder(r) || id(r, "id") == at).collect();
    let Some(i) = seq.iter().position(|r| id(r, "id") == at) else { return (None, None) };
    let link = |r: &Value| (ms::piece_path(book, &id(r, "id")), ms::heading(r));
    (i.checked_sub(1).map(|k| link(seq[k])), seq.get(i + 1).map(|r| link(r)))
}

fn moving(rows: &[Value], book: (&str, &str), at: &str) -> Option<Move> {
    let near = ms::near(rows, at)?;
    let a = find("ms_move");
    let to = |v: Option<String>, label: &'static str| {
        v.and_then(|v| Act::new(a, &[book.0, at], false).map(|x| x.with("to", Some(v)).named(label)))
    };
    Some(Move {
        up: to(near.up, words::MS_ACT_UP),
        down: to(near.down, words::MS_ACT_DOWN),
        to: Act::new(a, &[book.0, at], false)?,
        here: near.here,
        slots: ms::slots(rows, book, at),
    })
}

pub async fn piece_page(web: &Web, who: &Caller, book: &str, at: &str, ask: &Ask<'_>, draft: Option<&Draft>) -> Doc {
    if let Some(d) = refused(web) {
        return d;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (tree, item, lib) = tokio::join!(
        web.api.get(b.clone(), format!("/ms/tree?id={book}")),
        web.api.get(b.clone(), format!("/item?id={at}")),
        web.api.get(b.clone(), format!("/ms/library?id={at}"))
    );
    let tree = match tree {
        Ok(t) => t,
        Err(e) => return tree_failed(&e),
    };
    let rows = list(&tree, "items");
    let Some(row) = rows.iter().find(|r| id(r, "id") == at) else {
        return fail(404, "not_found", words::ms_say("ms_not_in_book"));
    };
    let item = match item {
        Ok(v) => v,
        // 차례에 있는데 글이 없으면(그 사이 지웠으면) 없는 글이다
        Err(ApiFail::Refused(404, _)) => return fail(404, "not_found", words::ms_say("ms_not_in_book")),
        Err(e) => {
            let (status, code) = e.status();
            return Doc::fail(status, code, None);
        }
    };
    let book_title = get(&tree, "root").map_or("", |r| s(r, "title")).to_owned();
    let version = id(&item, "version");
    // 본문은 다섯 쪽까지 이어 붙인다. 더 길거나 다 읽지 못하면 첫 쪽만 보이고 본문은 고치지 않는다
    let (body, locked) = match crate::views::item::reading(web, b, at, &item, 1).await {
        Ok(r) if r.page.is_some() => (r.body, Some("ms_body_paged")),
        Ok(r) if r.seam_fail => (r.body, Some("ms_body_seam")),
        Ok(r) if r.body.chars().count() > ms::BODY_MAX => (r.body, Some("ms_body_long")),
        Ok(r) => (r.body, None),
        Err(e) => {
            let (status, code) = e.status();
            return Doc::fail(status, code, None);
        }
    };
    let role = ms::role_of(row).to_owned();
    let sheet = ms::is_sheet(row);
    let mut meta = Vec::new();
    if role != "scene" && !role.is_empty() {
        meta.push(words::ms_role(&role).to_owned());
    }
    meta.extend(ms::chars_meta(row));
    let synopsis = prop(&item, "synopsis");
    let status = prop(&item, "scene_status");
    let include = prop(&item, "include");
    let edit = (s(&item, "type") == PIECE_TYPE && !version.is_empty())
        .then(|| Act::new(find("ms_save"), &[book, at], true).map(|a| a.with("v", Some(version.clone()))))
        .flatten()
        .map(|act| {
            let d = draft.cloned().unwrap_or_default();
            Edit {
                act,
                title: d.title.unwrap_or_else(|| s(&item, "title").to_owned()),
                synopsis: d.synopsis.unwrap_or_else(|| synopsis.clone()),
                status: d.status.unwrap_or_else(|| status.clone()),
                include: d.include.unwrap_or_else(|| if include == ms::INCLUDE_OUT { include.clone() } else { ms::INCLUDE_IN.to_owned() }),
                body: locked.is_none().then(|| d.body.unwrap_or_else(|| body.clone())),
            }
        });
    let (prev, next) = turn(rows, book, at);
    // 휴지통으로 보내면 차례로, 되살리면 이 글로 돌아온다(노트인 글만, API 가 사람만 받는다)
    let gone = s(&item, "status") == "cancelled";
    let trash = (s(&item, "kind") == "note" && !version.is_empty())
        .then(|| {
            let (name, back) = if gone { ("item_restore", ms::piece_path(book, at)) } else { ("item_trash", ms::book_path(book)) };
            Act::new(find(name), &[at], false).map(|a| a.with("v", Some(version.clone())).with("back", Some(back)))
        })
        .flatten();
    // 스냅샷은 본문을 남긴다. 본문이 없는 장과 폴더에는 없다
    let snaps = (s(&item, "type") == PIECE_TYPE && !(ms::HOLDERS.contains(&role.as_str()) && body.trim().is_empty()))
        .then(|| crate::ms_snap::snaps_path(book, at));
    let piece = Piece {
        id: at.to_owned(),
        title: ms::heading(row),
        role,
        version,
        meta,
        status,
        synopsis,
        body,
        out: include == ms::INCLUDE_OUT,
        prev,
        next,
        edit,
        moving: moving(rows, (book, &book_title), at),
        locked,
        files: if sheet { Vec::new() } else { ms::files(book, Some(at)) },
        sheet,
        read: (!sheet && matches!(get(row, "counted"), Some(Value::Bool(true)))).then(|| crate::ms_read::read_href(book, None, Some(at))),
        snaps,
        lib: if sheet {
            None
        } else {
            lib.ok().and_then(|l| crate::ms_lib::piece_lib(&crate::ms_lib::read_lib(&l, book, &book_title), book, at))
        },
        gone,
        trash,
    };
    let title = piece.title.clone();
    // 넓은 화면(1200 이상)은 왼쪽에 차례를 싣는다(두 칸). 시트는 자료집 화면이 따로라 한 칸 그대로다
    let left = (!sheet).then(|| side_toc(rows, book, &book_title, at));
    let view = MsView {
        book: Some((book.to_owned(), book_title, ms::book_path(book))),
        page: Page::Piece(Box::new(piece)),
        old: old_links(web, book, Some(at)),
    };
    let mut d = page(who, ms::piece_path(book, at), title, view, ask);
    if let Some(left) = left {
        let close = Close { href: ms::book_path(book), label: words::DETAIL_LIST, icon: Icon::Book };
        d.tri =
            Some(Tri { line: vec![left], label: words::DETAIL_PIECE, close: Some(close), pair: Some(Pair::Detail), ..Default::default() });
    }
    d
}

/// 글 화면 왼쪽 칸의 차례(넓은 화면 두 칸): 차례 줄과 이어 보기만 싣는다. 지금 글 줄에 표시를 단다. 이미 읽은 나무로 짓는다.
fn side_toc(rows: &[Value], book: &str, title: &str, at: &str) -> Block {
    let (pieces, chars) = ms::count(rows);
    let lines = ms::visible(rows).into_iter().map(|r| ms::line(book, r)).map(|l| ms::Line { sel: l.id == at, ..l }).collect();
    let toc =
        Toc { lines, pieces, chars, add: None, files: Vec::new(), read: crate::ms_read::read_path(book), lib: None, trash: Vec::new() };
    Block::Ms(Box::new(MsView {
        book: Some((book.to_owned(), title.to_owned(), ms::book_path(book))),
        page: Page::Toc(Box::new(toc)),
        old: Vec::new(),
    }))
}

/// 차례 화면(넓은 화면 두 칸): 맨 위 글(장이 아닌 첫 글)을 오른쪽에 열고 그 줄에 표시를 단다. 글이 없거나 못 읽으면
/// 오른쪽은 안내 한 줄이다. 자료집 화면은 그대로 한 칸이다.
pub async fn pair_toc(web: &Web, who: &Caller, d: &mut Doc, book: &str) {
    if d.status != 200 {
        return;
    }
    let Some(toc) = d.blocks.iter_mut().find_map(|b| match b {
        Block::Ms(v) => match &mut v.page {
            Page::Toc(t) => Some(t),
            _ => None,
        },
        _ => None,
    }) else {
        return;
    };
    let first = toc.lines.iter().position(|l| !l.head);
    let mut detail = Vec::new();
    if let Some(i) = first {
        let at = toc.lines[i].id.clone();
        let p = piece_page(web, who, book, &at, &Ask { did: None, say: None }, None).await;
        if p.status == 200 {
            detail = p.blocks;
            // 옛 화면 링크는 차례 쪽 하나만 둔다
            for b in &mut detail {
                if let Block::Ms(v) = b {
                    v.old.clear();
                }
            }
            if let Some(Block::Ms(v)) = d.blocks.iter_mut().find(|b| matches!(b, Block::Ms(_)))
                && let Page::Toc(t) = &mut v.page
            {
                t.lines[i].sel = true;
            }
        }
    }
    d.tri = Some(Tri { detail, label: words::DETAIL_PIECE, pair: Some(Pair::Detail), ..Default::default() });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn book_meta_reads_the_summary() {
        let b = Value::dict([
            ("episodes", Value::int(24)),
            ("total_chars_sp", Value::int(123_456)),
            ("edited_at", Value::str("2026-12-28T13:20:00+09:00")),
        ]);
        assert_eq!(book_meta(Some(&b)), ["회차 24", "123,456자", "12.28 수정"]);
        assert!(book_meta(None).is_empty());
        assert!(digits("5208") && !digits("0") && !digits("12a") && !digits(""));
    }
}
