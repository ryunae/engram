//! 원고 자료(2026-12-29 옛 화면 `/write` 의 자료 칸과 자료집 화면에서 옮김). HTML 은 `parts::ms_more` 다.
//!
//! 자료는 인물, 아이템, 장소, 설정 시트(틀 「원고 글」의 노트, 역할 `character`, `item`, `place`, `lore`)다. 여러 원고가 함께 쓰는
//! 시트는 자료집(틀 「자료집」의 프로젝트)에 있고 원고가 자료집으로 `bookmark` 를 건다. 옛 원고에는 원고 안에 남은 시트도 있다.
//! 읽기는 API `GET /ms/library`(원고나 글 하나가 쓰는 자료집과 시트, 글이면 시트마다 그 글에서 건 연결)다.
//!
//! - 차례(`/write/<원고>`): 이은 자료집(누르면 자료집 화면), 원고 안의 시트, 「자료집 연결」(틀 「자료집」의 프로젝트를 골라 잇고 끊기).
//! - 자료집(`/write/<자료집>`): 시트를 종류마다 묶어 보이고(누르면 글 화면에서 제목과 본문을 고친다) 「시트 추가」가 있다.
//! - 글 화면: 이 글에 연결한 시트(누르면 시트 화면)와 「자료 연결」(쓸 수 있는 시트를 골라 잇고 끊기). 연결 종류는 시트의 역할이
//!   정한다(인물 `cast`, 장소 `setting`, 아이템과 설정 `bookmark`). 연결한 시트는 봇이 이 글을 읽을 때 전문을 함께 읽는다.
//!
//! 쓰기는 사람만이고(`ms_write::run` 이 여기로 넘긴다) 주인 이름표로 API `POST /link`, `POST /link/remove`, `POST /ms/add` 를 부른다.
//! 끊기는 연결 줄 하나만 지우고 시트와 글은 그대로라 다시 이으면 된다. 새 자료집 만들기는 옮기지 않았다(틀이 없으면 옛 화면이
//! `POST /ms/init` 으로 틀을 만든다. 운영 DB 의 틀을 바꾸는 일이라 따로 정한다).

use engram_core::json::Value;

use crate::Web;
use crate::actions::find;
use crate::api::bearer;
use crate::doc::{Act, Pick, inline};
use crate::guard::Caller;
use crate::ledger::{get, id, items, list, n, s, won};
use crate::ms;
use crate::ms_write::{Did, Fail, dict, fail_of, field, key_ok, num, owner, tree};
use crate::views::ms::digits;
use crate::words;
use crate::words::clip;

/// 자료집 프로젝트의 틀(DB 값, `manuscript.shelf_frame()`).
pub const SHELF_TYPE: &str = "자료집";
/// 원고 프로젝트의 틀.
pub const BOOK_TYPE: &str = crate::views::ms::BOOK_TYPE;
/// 시트의 역할과 글에서 그 시트로 거는 연결 종류. 화면은 이 차례로 묶는다(옛 화면과 같다).
pub const SHEET_ROLES: [(&str, &str); 4] = [("character", "cast"), ("item", "bookmark"), ("place", "setting"), ("lore", "bookmark")];
/// 원고가 자료집으로 거는 연결.
pub const SHELF_LINK: &str = "bookmark";
/// 여기서 맡는 쓰기.
pub const WRITES: [&str; 3] = ["ms_sheets", "ms_shelves", "ms_sheet_add"];
/// 시트 한 줄 요약의 길이.
const SUMMARY_MAX: usize = 60;

pub fn kind_of(role: &str) -> Option<&'static str> {
    SHEET_ROLES.iter().find(|(r, _)| *r == role).map(|(_, k)| *k)
}

/// 시트 하나.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub id: String,
    pub title: String,
    pub role: String,
    /// 본문 첫 줄(API 가 120자까지 자른 것을 더 줄인다). 자료집 화면은 비어 있다.
    pub summary: String,
    pub chars: i128,
    /// 그 시트의 글 화면(자료집이나 원고 아래).
    pub href: String,
    /// 이 시트가 든 곳(자료집이나 원고)의 이름.
    pub home: String,
    /// 이 글에서 이 시트로 건 연결(글 화면만).
    pub link: Option<String>,
}

impl Sheet {
    /// 둘째 줄: 종류(종류로 묶은 곳에서는 뺀다)와 첫 줄(없으면 글자 수).
    pub fn meta(&self, with_role: bool) -> Vec<String> {
        let mut m: Vec<String> = with_role.then(|| words::ms_role(&self.role).to_owned()).into_iter().collect();
        if !self.summary.is_empty() {
            m.push(self.summary.clone());
        } else if self.chars > 0 {
            m.push(words::ms_chars(&won(self.chars)));
        }
        m
    }
}

/// 원고가 이은 자료집 한 줄.
#[derive(Clone, Debug)]
pub struct ShelfRow {
    pub id: String,
    pub title: String,
    pub href: String,
    pub sheets: usize,
    /// 이 자료집을 함께 쓰는 다른 원고.
    pub others: Vec<String>,
    /// 원고에서 이 자료집으로 건 연결.
    pub link: String,
}

impl ShelfRow {
    pub fn meta(&self) -> Vec<String> {
        let mut m = vec![words::ms_sheets(self.sheets)];
        if !self.others.is_empty() {
            m.push(words::ms_shared(&self.others.join(", ")));
        }
        m
    }
}

/// `GET /ms/library` 의 답을 읽은 것.
#[derive(Clone, Debug, Default)]
pub struct Lib {
    /// 연 것의 틀(원고면 「원고」, 자료집이면 「자료집」).
    pub kind: String,
    pub shelves: Vec<ShelfRow>,
    /// 쓸 수 있는 시트 모두(자료집 차례, 다음 원고 안).
    pub sheets: Vec<Sheet>,
    /// 원고 안의 시트 수(`sheets` 의 끝 쪽).
    pub local: usize,
}

fn sheets_of(v: &Value, home: (&str, &str)) -> Vec<Sheet> {
    items(v)
        .iter()
        .filter(|x| kind_of(s(x, "role")).is_some() && digits(&id(x, "id")))
        .map(|x| {
            let sid = id(x, "id");
            Sheet {
                href: ms::piece_path(home.0, &sid),
                title: s(x, "title").to_owned(),
                role: s(x, "role").to_owned(),
                summary: clip(s(x, "summary").trim(), SUMMARY_MAX),
                chars: n(x, "chars"),
                home: home.1.to_owned(),
                link: get(x, "linked").map(|l| id(l, "link")).filter(|l| digits(l)),
                id: sid,
            }
        })
        .collect()
}

/// 원고(`book`, 그 이름 `title`)나 그 글의 자료를 읽는다.
pub fn read_lib(v: &Value, book: &str, title: &str) -> Lib {
    let mut out = Lib { kind: get(v, "book").map_or("", |b| s(b, "type")).to_owned(), ..Lib::default() };
    for b in list(v, "libraries") {
        let sid = id(b, "id");
        if !digits(&sid) {
            continue;
        }
        let sheets = sheets_of(get(b, "sheets").unwrap_or(&Value::Null), (&sid, s(b, "title")));
        out.shelves.push(ShelfRow {
            href: ms::book_path(&sid),
            title: s(b, "title").to_owned(),
            sheets: sheets.len(),
            others: list(b, "books").iter().map(|o| s(o, "title").to_owned()).collect(),
            link: id(b, "link"),
            id: sid,
        });
        out.sheets.extend(sheets);
    }
    let local = sheets_of(get(v, "local").unwrap_or(&Value::Null), (book, title));
    out.local = local.len();
    out.sheets.extend(local);
    out
}

/// 글 화면의 자료 칸.
#[derive(Clone, Debug)]
pub struct PieceLib {
    pub linked: Vec<Sheet>,
    pub act: Option<Act>,
    /// 시트 종류마다 고르기 목록.
    pub groups: Vec<(&'static str, Vec<Pick>)>,
    pub all: usize,
}

/// 쓸 수 있는 시트가 하나도 없으면 칸이 없다.
pub fn piece_lib(lib: &Lib, book: &str, at: &str) -> Option<PieceLib> {
    if lib.sheets.is_empty() {
        return None;
    }
    // 자료집이 여럿이거나 원고 안 시트가 섞였으면 든 곳을 둘째 줄에 적는다
    let homes = lib.shelves.len() + usize::from(lib.local > 0);
    let groups = SHEET_ROLES
        .iter()
        .map(|(role, _)| {
            let picks = lib
                .sheets
                .iter()
                .filter(|x| x.role == *role)
                .map(|x| Pick {
                    name: "sheet",
                    value: x.id.clone(),
                    label: x.title.clone(),
                    meta: (homes > 1)
                        .then(|| x.home.clone())
                        .into_iter()
                        .chain((!x.summary.is_empty()).then(|| x.summary.clone()))
                        .collect(),
                    on: x.link.is_some(),
                })
                .collect::<Vec<_>>();
            (*role, picks)
        })
        .filter(|(_, p)| !p.is_empty())
        .collect();
    Some(PieceLib {
        linked: lib.sheets.iter().filter(|x| x.link.is_some()).cloned().collect(),
        act: Act::new(find("ms_sheets"), &[book, at], true),
        groups,
        all: lib.sheets.len(),
    })
}

/// 차례의 자료집 칸.
#[derive(Clone, Debug)]
pub struct BookLib {
    pub shelves: Vec<ShelfRow>,
    pub local: Vec<Sheet>,
    pub act: Option<Act>,
    /// 틀 「자료집」의 프로젝트 모두(이은 것은 켜짐).
    pub picks: Vec<Pick>,
}

/// 자료집 프로젝트(`GET /projects?all=1` 에서): (번호, 이름). 「프로젝트 없음」 줄은 번호가 없어 빠진다.
pub fn shelf_projects(projects: &Value, book: &str) -> Vec<(String, String)> {
    items(projects)
        .iter()
        .filter(|p| s(p, "type") == SHELF_TYPE)
        .map(|p| (id(p, "id"), s(p, "name").to_owned()))
        .filter(|(i, _)| digits(i) && i != book)
        .collect()
}

/// 이은 자료집도, 원고 안 시트도, 이을 자료집도 없으면 칸이 없다.
pub fn book_lib(lib: &Lib, projects: Option<&Value>, book: &str) -> Option<BookLib> {
    let all = projects.map(|p| shelf_projects(p, book)).unwrap_or_default();
    let local: Vec<Sheet> = lib.sheets[lib.sheets.len() - lib.local..].to_vec();
    if lib.shelves.is_empty() && local.is_empty() && all.is_empty() {
        return None;
    }
    let picks = all
        .into_iter()
        .map(|(i, name)| Pick { name: "shelf", on: lib.shelves.iter().any(|b| b.id == i), value: i, label: name, meta: Vec::new() })
        .collect::<Vec<_>>();
    Some(BookLib {
        shelves: lib.shelves.clone(),
        local,
        act: (!picks.is_empty()).then(|| Act::new(find("ms_shelves"), &[book], true)).flatten(),
        picks,
    })
}

/// 자료집 화면: 시트를 종류마다 묶는다.
#[derive(Clone, Debug)]
pub struct ShelfView {
    pub groups: Vec<(&'static str, Vec<Sheet>)>,
    pub add: Option<SheetAdd>,
}

/// 시트 추가 양식.
#[derive(Clone, Debug)]
pub struct SheetAdd {
    pub act: Act,
    /// 다시 눌러도 하나만 생기게 하는 열쇠.
    pub key: String,
    pub role: &'static str,
}

/// 자료집 나무(`GET /ms/tree`)에서. 휴지통의 시트와 시트가 아닌 글은 뺀다.
pub fn shelf_view(rows: &[Value], shelf: &str, title: &str) -> ShelfView {
    let groups = SHEET_ROLES
        .iter()
        .map(|(role, _)| {
            let sheets = rows
                .iter()
                .filter(|r| ms::role_of(r) == *role && s(r, "status") != "cancelled")
                .map(|r| {
                    let sid = id(r, "id");
                    Sheet {
                        href: ms::piece_path(shelf, &sid),
                        title: s(r, "title").to_owned(),
                        role: (*role).to_owned(),
                        summary: String::new(),
                        chars: n(r, "chars_sp"),
                        home: title.to_owned(),
                        link: None,
                        id: sid,
                    }
                })
                .collect::<Vec<_>>();
            (*role, sheets)
        })
        .filter(|(_, x)| !x.is_empty())
        .collect();
    ShelfView {
        groups,
        add: Act::new(find("ms_sheet_add"), &[shelf], true).map(|act| SheetAdd {
            act,
            key: engram_cli::ids::uuid4().replace('-', ""),
            role: SHEET_ROLES[0].0,
        }),
    }
}

// --- .json, .md ---

fn sheet_json(x: &Sheet) -> Value {
    Value::dict([
        ("id", Value::str(&x.id)),
        ("title", Value::str(&x.title)),
        ("role", Value::str(&x.role)),
        ("summary", Value::str(&x.summary)),
        ("chars", Value::int(x.chars)),
        ("href", Value::str(&x.href)),
        ("home", Value::str(&x.home)),
        ("linked", Value::Bool(x.link.is_some())),
    ])
}

fn picks_json(p: &[Pick]) -> Value {
    Value::List(
        p.iter()
            .map(|x| Value::dict([("value", Value::str(&x.value)), ("label", Value::str(&x.label)), ("on", Value::Bool(x.on))]))
            .collect(),
    )
}

pub fn piece_json(p: &PieceLib) -> Value {
    Value::dict([
        ("linked", Value::List(p.linked.iter().map(sheet_json).collect())),
        ("act", p.act.as_ref().map_or(Value::Null, crate::doc::act_value)),
        ("picks", picks_json(&p.groups.iter().flat_map(|(_, x)| x.iter().cloned()).collect::<Vec<_>>())),
    ])
}

pub fn book_json(b: &BookLib) -> Value {
    Value::dict([
        (
            "shelves",
            Value::List(
                b.shelves
                    .iter()
                    .map(|x| {
                        Value::dict([
                            ("id", Value::str(&x.id)),
                            ("title", Value::str(&x.title)),
                            ("href", Value::str(&x.href)),
                            ("sheets", Value::int(x.sheets as i128)),
                            ("shared_with", Value::List(x.others.iter().map(Value::str).collect())),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("local", Value::List(b.local.iter().map(sheet_json).collect())),
        ("act", b.act.as_ref().map_or(Value::Null, crate::doc::act_value)),
        ("picks", picks_json(&b.picks)),
    ])
}

pub fn shelf_json(v: &ShelfView) -> Value {
    Value::dict([
        ("kind", Value::str("shelf")),
        ("sheets", Value::List(v.groups.iter().flat_map(|(_, x)| x.iter().map(sheet_json)).collect())),
        (
            "add",
            v.add.as_ref().map_or(Value::Null, |a| {
                Value::dict([
                    ("act", crate::doc::act_value(&a.act)),
                    ("roles", Value::List(SHEET_ROLES.iter().map(|(r, _)| Value::str(*r)).collect())),
                    ("role", Value::str(a.role)),
                ])
            }),
        ),
    ])
}

fn sheet_md(out: &mut String, x: &Sheet) {
    let mut cells = vec![format!("[{}]({}.md)", inline(&x.title), x.href)];
    cells.extend(x.meta(true).iter().map(|m| inline(m)));
    out.push_str(&format!("- {}\n", cells.join(" | ")));
}

pub fn piece_md(out: &mut String, p: &PieceLib) {
    out.push_str(&format!("## {}\n\n", words::MS_LIB));
    if p.linked.is_empty() {
        out.push_str(&format!("{}\n", words::MS_LIB_NONE));
    }
    p.linked.iter().for_each(|x| sheet_md(out, x));
    out.push('\n');
    if let Some(a) = &p.act {
        out.push_str(&crate::doc::act_line(a));
        let all: Vec<String> = p.groups.iter().flat_map(|(_, x)| x.iter().map(|k| format!("`{}` {}", k.value, inline(&k.label)))).collect();
        out.push_str(&format!("- sheet (여럿): {}\n\n", all.join(", ")));
    }
}

pub fn book_md(out: &mut String, b: &BookLib) {
    out.push_str(&format!("## {}\n\n", words::MS_SHELVES));
    for x in &b.shelves {
        let mut cells = vec![format!("[{}]({}.md)", inline(&x.title), x.href)];
        cells.extend(x.meta().iter().map(|m| inline(m)));
        out.push_str(&format!("- {}\n", cells.join(" | ")));
    }
    if !b.local.is_empty() {
        out.push_str(&format!("\n### {}\n\n", words::MS_LOCAL));
        b.local.iter().for_each(|x| sheet_md(out, x));
    }
    out.push('\n');
    if let Some(a) = &b.act {
        out.push_str(&crate::doc::act_line(a));
        let all: Vec<String> = b.picks.iter().map(|k| format!("`{}` {}", k.value, inline(&k.label))).collect();
        out.push_str(&format!("- shelf (여럿): {}\n\n", all.join(", ")));
    }
}

pub fn shelf_md(out: &mut String, v: &ShelfView) {
    if v.groups.is_empty() {
        out.push_str(&format!("{}\n\n", words::MS_SHELF_EMPTY));
    }
    for (role, x) in &v.groups {
        out.push_str(&format!("## {} ({})\n\n", words::ms_role(role), x.len()));
        x.iter().for_each(|k| sheet_md(out, k));
        out.push('\n');
    }
    if let Some(a) = &v.add {
        out.push_str(&format!("## {}\n\n", words::MS_SHEET_ADD));
        out.push_str(&crate::doc::act_line(&a.act));
        let roles: Vec<&str> = SHEET_ROLES.iter().map(|(r, _)| *r).collect();
        out.push_str(&format!("- title, role ({}), key\n\n", roles.join(", ")));
    }
}

// --- 쓰기 ---

async fn library(web: &Web, who: &Caller, at: &str) -> Result<Value, Fail> {
    web.api.get(bearer(who, || web.cfg.owner_token()), format!("/ms/library?id={at}")).await.map_err(fail_of)
}

async fn link(web: &Web, who: &Caller, from: &str, to: &str, kind: &str) -> Result<(), Fail> {
    let mut body = vec![("from", num(from)), ("to", num(to)), ("kind", Value::str(kind))];
    owner(web, &mut body);
    web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/link", &dict(body)).await.map_err(fail_of).map(|_| ())
}

async fn unlink(web: &Web, who: &Caller, link_id: &str) -> Result<(), Fail> {
    let mut body = vec![("id", num(link_id))];
    owner(web, &mut body);
    web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/link/remove", &dict(body)).await.map_err(fail_of).map(|_| ())
}

/// 양식에서 고른 값들(같은 이름 여럿). 모두 고를 수 있는 값이어야 한다.
fn chosen<'a>(form: &'a [(String, String)], name: &str, allowed: &[&str]) -> Result<Vec<&'a str>, Fail> {
    let picked: Vec<&str> = form.iter().filter(|(k, _)| k == name).map(|(_, v)| v.as_str()).collect();
    if picked.iter().any(|v| !allowed.contains(v)) {
        return Err((409, "ms_bad_sheet"));
    }
    Ok(picked)
}

/// 글 화면의 「자료 연결」: 고른 시트는 잇고 고르지 않은 시트는 끊는다.
async fn set_sheets(web: &Web, who: &Caller, book: &str, at: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    if !digits(book) || !digits(at) {
        return Err((404, "not_found"));
    }
    let (t, lib) = tokio::join!(tree(web, who, book), library(web, who, at));
    let t = t?;
    if !ms::visible(list(&t, "items")).iter().any(|r| id(r, "id") == at) {
        return Err((404, "ms_not_in_book"));
    }
    let lib = read_lib(&lib?, book, "");
    let ids: Vec<&str> = lib.sheets.iter().map(|x| x.id.as_str()).collect();
    let want = chosen(form, "sheet", &ids)?;
    let mut changed = 0;
    for x in &lib.sheets {
        match (want.contains(&x.id.as_str()), &x.link) {
            (true, None) => link(web, who, at, &x.id, kind_of(&x.role).unwrap_or("bookmark")).await?,
            (false, Some(l)) => unlink(web, who, l).await?,
            _ => continue,
        }
        changed += 1;
    }
    let code = if changed == 0 { "ms_unchanged" } else { "ms_sheets_saved" };
    Ok(Did { code, to: ms::piece_path(book, at), item: at.to_owned() })
}

/// 차례의 「자료집 연결」: 고른 자료집은 잇고 고르지 않은 자료집은 끊는다.
async fn set_shelves(web: &Web, who: &Caller, book: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    if !digits(book) {
        return Err((404, "not_found"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (lib, projects) = tokio::join!(library(web, who, book), web.api.get(b, "/projects?all=1".to_owned()));
    let lib = read_lib(&lib?, book, "");
    if lib.kind != BOOK_TYPE {
        return Err((404, "not_found"));
    }
    let all = shelf_projects(&projects.map_err(fail_of)?, book);
    let ids: Vec<&str> = all.iter().map(|(i, _)| i.as_str()).collect();
    let want = chosen(form, "shelf", &ids)?;
    let mut changed = 0;
    for (sid, _) in &all {
        let now = lib.shelves.iter().find(|x| &x.id == sid);
        match (want.contains(&sid.as_str()), now) {
            (true, None) => link(web, who, book, sid, SHELF_LINK).await?,
            (false, Some(x)) if digits(&x.link) => unlink(web, who, &x.link).await?,
            _ => continue,
        }
        changed += 1;
    }
    let code = if changed == 0 { "ms_unchanged" } else { "ms_shelves_saved" };
    Ok(Did { code, to: ms::book_path(book), item: book.to_owned() })
}

/// 자료집의 「시트 추가」. 제목과 종류를 받아 자료집 맨 뒤에 넣고 그 시트 화면으로 간다.
async fn add_sheet(web: &Web, who: &Caller, shelf: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    if !digits(shelf) {
        return Err((404, "not_found"));
    }
    let title = field(form, "title").unwrap_or("").trim();
    if title.is_empty() {
        return Err((400, "ms_need_title"));
    }
    if title.chars().count() > ms::TITLE_MAX {
        return Err((400, "bad_form"));
    }
    let role = field(form, "role").filter(|r| kind_of(r).is_some()).ok_or((400, "ms_bad_role"))?;
    let key = field(form, "key").filter(|k| key_ok(k)).ok_or((400, "bad_form"))?;
    let lib = read_lib(&library(web, who, shelf).await?, shelf, "");
    if lib.kind != SHELF_TYPE {
        return Err((404, "not_found"));
    }
    let mut body = vec![
        ("said_by", Value::str("user")),
        ("parent", num(shelf)),
        ("title", Value::str(title)),
        ("role", Value::str(role)),
        ("source_key", Value::Str(format!("web-ms-{key}"))),
    ];
    owner(web, &mut body);
    let out = web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/ms/add", &dict(body)).await.map_err(|e| match &e {
        crate::api::ApiFail::Refused(_, w) if w == "invalid_props" => (422, "ms_bad_role"),
        _ => fail_of(e),
    })?;
    let made = get(&out, "item").map(|i| id(i, "id")).filter(|i| digits(i)).ok_or((502, "api_broken"))?;
    Ok(Did { code: "ms_added", to: ms::piece_path(shelf, &made), item: made })
}

/// 자료 쓰기 하나. `book` 은 원고나 자료집, `at` 은 글(없으면 빈 글자)이다.
pub(crate) async fn act(web: &Web, who: &Caller, name: &str, book: &str, at: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    match name {
        "ms_sheets" => set_sheets(web, who, book, at, form).await,
        "ms_shelves" => set_shelves(web, who, book, form).await,
        "ms_sheet_add" => add_sheet(web, who, book, form).await,
        _ => Err((501, "not_built")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib_answer() -> Value {
        let sheet = |i: &str, role: &str, t: &str, linked: Option<&str>| {
            Value::dict([
                ("id", Value::Int(i.into())),
                ("title", Value::str(t)),
                ("role", Value::str(role)),
                ("summary", Value::str("첫 줄")),
                ("chars", Value::int(10)),
                ("linked", linked.map_or(Value::Null, |l| Value::dict([("link", Value::Int(l.into())), ("kind", Value::str("cast"))]))),
            ])
        };
        Value::dict([
            ("book", Value::dict([("id", Value::Int("1".into())), ("type", Value::str("원고"))])),
            (
                "libraries",
                Value::List(vec![Value::dict([
                    ("id", Value::Int("50".into())),
                    ("title", Value::str("세계")),
                    ("link", Value::Int("70".into())),
                    ("books", Value::List(vec![Value::dict([("id", Value::Int("2".into())), ("title", Value::str("다른 원고"))])])),
                    (
                        "sheets",
                        Value::List(vec![
                            sheet("51", "character", "선장", Some("80")),
                            sheet("52", "lore", "바다 규칙", None),
                            sheet("53", "collection", "모음", None),
                        ]),
                    ),
                ])]),
            ),
            ("local", Value::List(vec![sheet("60", "place", "항구", None)])),
        ])
    }

    #[test]
    fn library_reads_shelves_then_local_sheets() {
        let lib = read_lib(&lib_answer(), "1", "원고");
        assert_eq!(lib.kind, "원고");
        let ids: Vec<&str> = lib.sheets.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["51", "52", "60"], "모음 같은 다른 역할은 뺀다");
        assert_eq!(lib.local, 1);
        assert_eq!(lib.shelves[0].meta(), ["시트 2개", "함께 쓰는 원고: 다른 원고"]);
        assert_eq!(lib.sheets[0].href, "/write/50/51");
        assert_eq!(lib.sheets[2].href, "/write/1/60");
        assert_eq!(lib.sheets[0].link.as_deref(), Some("80"));

        let p = piece_lib(&lib, "1", "11").unwrap();
        assert_eq!(p.linked.len(), 1);
        let roles: Vec<&str> = p.groups.iter().map(|(r, _)| *r).collect();
        assert_eq!(roles, ["character", "place", "lore"], "옛 화면 차례(인물, 아이템, 장소, 설정)에서 빈 것만 빠진다");
        assert_eq!(p.groups[0].1[0].meta, ["세계", "첫 줄"], "든 곳이 둘이면 든 곳을 적는다");
        assert!(piece_lib(&Lib::default(), "1", "11").is_none());

        let projects = Value::List(vec![
            Value::dict([("id", Value::Int("50".into())), ("name", Value::str("세계")), ("type", Value::str("자료집"))]),
            Value::dict([("id", Value::Int("55".into())), ("name", Value::str("도시")), ("type", Value::str("자료집"))]),
            Value::dict([("id", Value::Null), ("name", Value::str("프로젝트 없음")), ("type", Value::Null)]),
        ]);
        let b = book_lib(&lib, Some(&projects), "1").unwrap();
        assert_eq!(b.picks.iter().map(|x| (x.value.as_str(), x.on)).collect::<Vec<_>>(), [("50", true), ("55", false)]);
        assert_eq!(b.local.len(), 1);
        assert!(book_lib(&Lib::default(), None, "1").is_none());
        assert_eq!(kind_of("place"), Some("setting"));
        assert_eq!(kind_of("scene"), None);
    }

    #[test]
    fn picked_values_must_be_on_the_screen() {
        let form = vec![("sheet".to_owned(), "51".to_owned()), ("sheet".to_owned(), "60".to_owned())];
        assert_eq!(chosen(&form, "sheet", &["51", "52", "60"]), Ok(vec!["51", "60"]));
        assert_eq!(chosen(&form, "sheet", &["51"]), Err((409, "ms_bad_sheet")));
        assert_eq!(chosen(&[], "sheet", &["51"]), Ok(vec![]));
    }
}
