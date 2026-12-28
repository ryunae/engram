//! 원고 스냅샷(`GET /write/<원고>/<글>/snapshots`, 2026-12-29 옛 화면 `/write` 의 스냅샷 칸에서 옮김). HTML 은 `parts::ms_snap`.
//!
//! 스냅샷은 글 하나의 그때 제목과 본문을 따로 남긴 것이다(`manuscript.snapshots`). 글 화면의 「스냅샷」 칩으로 온다.
//!
//! - 목록: `GET /ms/snapshots?id=<글>`(새것부터). 줄을 누르면 `?snap=<번호>` 로 그 스냅샷이 위에 펼쳐진다.
//! - 고른 스냅샷: 지금 글과 비교(기본, `GET /ms/snapshot/compare?id=<스냅샷>`, 다른 줄만, 노트 버전 비교와 같은 조각)와
//!   스냅샷 글(`&read=1`, `GET /ms/snapshot?id=&part=1`, 쪽으로 나뉜 긴 글은 첫 쪽만).
//! - 쓰기(사람만, `ms_write::run` 이 넘긴다. 주인 토큰과 주인 이름표):
//!   - 지금 글 저장(`ms_snap`, 칸 `label` 200자까지, 비어도 된다): API `POST /ms/snapshot`.
//!   - 이름 바꾸기(`ms_snap_name`, 칸 `label`): API `POST /ms/snapshot/rename`. 본문은 그대로다.
//!   - 되돌리기(`ms_restore`, 칸 `v` = 읽은 판): API `POST /ms/snapshot/restore`. API 가 지금 글을 「스냅샷 #N 되돌리기 전」으로 먼저
//!     남기므로 되돌린 것도 다시 되돌릴 수 있다. 지금 글과 같으면 바꾸지 않는다.
//!
//! 스냅샷 지우기는 옮기지 않았다(되돌릴 수 없고 API 도 없다). 두 스냅샷끼리 견주기(옛 화면 「비교 대상」)도 옛 화면에 남는다.

use engram_core::json::Value;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Chip, Doc, act_line, act_value, inline};
use crate::guard::Caller;
use crate::ledger::{get, id, items, list, md_href, n, s, won};
use crate::ms::{self, MsView, Page};
use crate::ms_write::{Did, Fail, dict, fail_of, field, num, owner, tree};
use crate::notes::{self, VerPiece};
use crate::views::ms::{Ask, PIECE_TYPE, digits, fail, old_links, page, refused, tree_failed};
use crate::words;

/// 여기서 맡는 쓰기.
pub const WRITES: [&str; 3] = ["ms_snap", "ms_snap_name", "ms_restore"];
/// 스냅샷 이름 한도(API `manuscript.snapshot_rename` 과 같다).
pub const LABEL_MAX: usize = 200;

pub fn snaps_path(book: &str, at: &str) -> String {
    format!("{}/snapshots", ms::piece_path(book, at))
}

pub fn snap_href(book: &str, at: &str, snap: &str) -> String {
    format!("{}?snap={snap}", snaps_path(book, at))
}

/// 스냅샷 한 줄.
#[derive(Clone, Debug)]
pub struct SnapRow {
    pub id: String,
    pub label: String,
    /// 남긴 때(「2026-12-28 13:20」).
    pub at: String,
    pub chars: i128,
    pub href: String,
    /// 지금 고른 스냅샷.
    pub on: bool,
}

impl SnapRow {
    /// 「#12 첫 초고」. 이름이 없으면 「이름 없음」.
    pub fn name(&self) -> String {
        let label = if self.label.is_empty() { words::MS_SNAP_UNNAMED } else { self.label.as_str() };
        format!("#{} {label}", self.id)
    }

    pub fn meta(&self) -> Vec<String> {
        vec![self.at.clone(), words::ms_chars(&won(self.chars))]
    }
}

/// 고른 스냅샷 하나.
#[derive(Clone, Debug)]
pub struct Shown {
    pub row: SnapRow,
    /// 스냅샷 글 보기(아니면 지금 글과 비교).
    pub read: bool,
    /// 지금 글과 비교, 스냅샷 글.
    pub tabs: Vec<Chip>,
    pub same: bool,
    pub pieces: Vec<VerPiece>,
    pub body: String,
    /// 쪽으로 나뉜 긴 스냅샷이라 첫 쪽만 보인다.
    pub cut: bool,
    /// 되돌리기(지금 글과 다를 때만).
    pub restore: Option<Act>,
    pub rename: Option<Act>,
}

#[derive(Clone, Debug)]
pub struct SnapView {
    pub id: String,
    /// 글 제목과 글 화면.
    pub title: String,
    pub back: String,
    pub rows: Vec<SnapRow>,
    pub shown: Option<Shown>,
    /// 지금 글 저장.
    pub save: Option<Act>,
}

impl SnapView {
    pub fn acts(&self) -> Vec<&Act> {
        let mut out: Vec<&Act> = self.save.iter().collect();
        if let Some(x) = &self.shown {
            out.extend(x.restore.iter().chain(x.rename.iter()));
        }
        out
    }
}

fn row_of(book: &str, at: &str, x: &Value, pick: Option<&str>) -> SnapRow {
    let sid = id(x, "id");
    SnapRow {
        label: s(x, "label").to_owned(),
        at: notes::short_at(s(x, "taken_at")),
        chars: n(x, "chars").max(0),
        href: snap_href(book, at, &sid),
        on: pick == Some(sid.as_str()),
        id: sid,
    }
}

fn api_fail(e: ApiFail) -> Doc {
    let (status, code) = e.status();
    Doc::fail(status, code, None)
}

/// 스냅샷 화면. `pick` 은 고른 스냅샷(`?snap=`), `read` 는 스냅샷 글 보기(`&read=1`)다.
pub async fn snaps_page(web: &Web, who: &Caller, book: &str, at: &str, pick: Option<&str>, read: bool, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web) {
        return d;
    }
    if pick.is_some_and(|x| !digits(x)) {
        return fail(404, "not_found", words::ms_say("ms_snap_gone"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let shown_get = |path: String| {
        let b = b.clone();
        async move { web.api.get(b, path).await }
    };
    let one = pick.map(|x| if read { format!("/ms/snapshot?id={x}&part=1") } else { format!("/ms/snapshot/compare?id={x}") });
    let (t, item, snaps, got) = tokio::join!(
        web.api.get(b.clone(), format!("/ms/tree?id={book}")),
        web.api.get(b.clone(), format!("/item?id={at}")),
        web.api.get(b.clone(), format!("/ms/snapshots?id={at}")),
        async {
            match one {
                Some(p) => Some(shown_get(p).await),
                None => None,
            }
        }
    );
    let t = match t {
        Ok(t) => t,
        Err(e) => return tree_failed(&e),
    };
    let Some(row) = list(&t, "items").iter().find(|r| id(r, "id") == at) else {
        return fail(404, "not_found", words::ms_say("ms_not_in_book"));
    };
    let item = match item {
        Ok(v) => v,
        Err(ApiFail::Refused(404, _)) => return fail(404, "not_found", words::ms_say("ms_not_in_book")),
        Err(e) => return api_fail(e),
    };
    if s(&item, "type") != PIECE_TYPE {
        return fail(404, "not_found", words::ms_say("ms_not_piece"));
    }
    let snaps = match snaps {
        Ok(v) => v,
        Err(e) => return api_fail(e),
    };
    let rows: Vec<SnapRow> = items(&snaps).iter().map(|x| row_of(book, at, x, pick)).collect();
    let version = id(&item, "version");
    let shown = match (pick, got) {
        (Some(x), Some(got)) => {
            // 다른 글의 스냅샷이나 없는 번호는 이 글의 목록에 없다
            let Some(r) = rows.iter().find(|r| r.id == x) else { return fail(404, "not_found", words::ms_say("ms_snap_gone")) };
            let got = match got {
                Ok(v) => v,
                Err(ApiFail::Refused(404, _)) => return fail(404, "not_found", words::ms_say("ms_snap_gone")),
                Err(e) => return api_fail(e),
            };
            let same = !read && matches!(get(&got, "same"), Some(Value::Bool(true)));
            let restore = (!same && !version.is_empty())
                .then(|| Act::new(find("ms_restore"), &[book, at, x], false))
                .flatten()
                .map(|a| a.with("v", Some(version.clone())));
            let rename = Act::new(find("ms_snap_name"), &[book, at, x], false);
            let base = snap_href(book, at, x);
            Some(Shown {
                row: r.clone(),
                read,
                tabs: vec![
                    Chip { code: "compare", label: words::MS_SNAP_COMPARE.to_owned(), count: None, href: base.clone(), here: !read },
                    Chip { code: "read", label: words::MS_SNAP_READ.to_owned(), count: None, href: format!("{base}&read=1"), here: read },
                ],
                same,
                pieces: if read { Vec::new() } else { notes::pieces_of(&got) },
                body: if read { s(&got, "body").to_owned() } else { String::new() },
                cut: read && n(&got, "body_parts") > 1,
                restore,
                rename,
            })
        }
        _ => None,
    };
    let title = ms::heading(row);
    let book_title = get(&t, "root").map_or("", |r| s(r, "title")).to_owned();
    let view = SnapView {
        id: at.to_owned(),
        title: title.clone(),
        back: ms::piece_path(book, at),
        rows,
        shown,
        save: Act::new(find("ms_snap"), &[book, at], true).map(crate::once::keyed),
    };
    let path = match pick {
        Some(x) if read => format!("{}&read=1", snap_href(book, at, x)),
        Some(x) => snap_href(book, at, x),
        None => snaps_path(book, at),
    };
    let view = MsView {
        book: Some((book.to_owned(), book_title, ms::book_path(book))),
        page: Page::Snaps(Box::new(view)),
        old: old_links(web, book, Some(at)),
    };
    page(who, path, format!("{title} {}", words::MS_SNAPS), view, ask)
}

/// 거절된 쓰기가 돌아갈 화면(고른 스냅샷이 있으면 그 스냅샷).
pub fn back(book: &str, at: &str, snap: &str) -> String {
    if digits(snap) { snap_href(book, at, snap) } else { snaps_path(book, at) }
}

// --- .json, .md ---

fn row_json(r: &SnapRow) -> Value {
    Value::dict([
        ("id", Value::str(&r.id)),
        ("label", Value::str(&r.label)),
        ("name", Value::str(r.name())),
        ("taken_at", Value::str(&r.at)),
        ("chars", Value::int(r.chars)),
        ("href", Value::str(&r.href)),
        ("on", Value::Bool(r.on)),
    ])
}

pub fn to_json(v: &SnapView) -> Value {
    Value::dict([
        ("kind", Value::str("snapshots")),
        ("id", Value::str(&v.id)),
        ("title", Value::str(&v.title)),
        ("piece", Value::str(&v.back)),
        ("save", v.save.as_ref().map_or(Value::Null, act_value)),
        ("send", Value::List(vec![Value::str("label")])),
        ("label_max", Value::int(LABEL_MAX as i128)),
        ("snapshots", Value::List(v.rows.iter().map(row_json).collect())),
        (
            "shown",
            v.shown.as_ref().map_or(Value::Null, |x| {
                Value::dict([
                    ("snapshot", row_json(&x.row)),
                    ("mode", Value::str(if x.read { "read" } else { "compare" })),
                    (
                        "tabs",
                        Value::List(
                            x.tabs
                                .iter()
                                .map(|c| {
                                    Value::dict([
                                        ("label", Value::str(&c.label)),
                                        ("href", Value::str(&c.href)),
                                        ("on", Value::Bool(c.here)),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                    ("same", Value::Bool(x.same)),
                    ("pieces", notes::pieces_json(&x.pieces)),
                    ("body", if x.read { Value::str(&x.body) } else { Value::Null }),
                    ("cut", Value::Bool(x.cut)),
                    ("restore", x.restore.as_ref().map_or(Value::Null, act_value)),
                    ("rename", x.rename.as_ref().map_or(Value::Null, act_value)),
                ])
            }),
        ),
    ])
}

pub fn to_md(out: &mut String, v: &SnapView) {
    out.push_str(&format!("[{}]({}.md)\n\n", inline(&v.title), v.back));
    if let Some(x) = &v.shown {
        out.push_str(&format!("## {}\n\n{}\n\n", inline(&x.row.name()), x.row.meta().join(" | ")));
        for c in &x.tabs {
            out.push_str(&format!("- [{}]({})\n", c.label, md_href(&c.href)));
        }
        out.push('\n');
        if x.read {
            out.push_str(&format!("{}\n\n", x.body.trim_end()));
            if x.cut {
                out.push_str(&format!("> {}\n\n", words::MS_SNAP_CUT));
            }
        } else if x.same {
            out.push_str(&format!("{}\n\n", words::MS_SNAP_SAME));
        } else {
            notes::pieces_md(out, &x.pieces);
        }
        for a in x.restore.iter().chain(x.rename.iter()) {
            out.push_str(&act_line(a));
        }
        out.push('\n');
    }
    if let Some(a) = &v.save {
        out.push_str(&format!("## {}\n\n", words::MS_SNAP_NEW));
        out.push_str(&act_line(a));
        out.push_str(&format!("- label ({LABEL_MAX}자까지, 없어도 된다)\n\n"));
    }
    out.push_str(&format!("## {} ({})\n\n", words::MS_SNAP_LIST, v.rows.len()));
    if v.rows.is_empty() {
        out.push_str(&format!("{}\n", words::MS_SNAP_EMPTY));
    }
    for r in &v.rows {
        out.push_str(&format!("- [{}]({}) | {}\n", inline(&r.name()), md_href(&r.href), r.meta().join(" | ")));
    }
    out.push('\n');
}

// --- 쓰기 ---

/// 글이 이 원고에 있고 원고 글인지 본다.
async fn check_piece(web: &Web, who: &Caller, book: &str, at: &str) -> Result<(), Fail> {
    if !digits(book) || !digits(at) {
        return Err((404, "not_found"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (t, item) = tokio::join!(tree(web, who, book), web.api.get(b, format!("/item?id={at}")));
    if !list(&t?, "items").iter().any(|r| id(r, "id") == at) {
        return Err((404, "ms_not_in_book"));
    }
    if s(&item.map_err(fail_of)?, "type") != PIECE_TYPE {
        return Err((409, "ms_not_piece"));
    }
    Ok(())
}

/// 스냅샷이 이 글의 것인지 본다.
async fn check_snap(web: &Web, who: &Caller, at: &str, snap: &str) -> Result<(), Fail> {
    if !digits(snap) {
        return Err((404, "ms_snap_gone"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let all = web.api.get(b, format!("/ms/snapshots?id={at}")).await.map_err(fail_of)?;
    if !items(&all).iter().any(|x| id(x, "id") == snap) {
        return Err((404, "ms_snap_gone"));
    }
    Ok(())
}

fn label_of(form: &[(String, String)]) -> Result<&str, Fail> {
    let label = field(form, "label").unwrap_or("").trim();
    if label.chars().count() > LABEL_MAX {
        return Err((400, "ms_name_long"));
    }
    Ok(label)
}

async fn snap(web: &Web, who: &Caller, book: &str, at: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    let label = label_of(form)?;
    check_piece(web, who, book, at).await?;
    let mut body = vec![("id", num(at))];
    if !label.is_empty() {
        body.push(("label", Value::str(label)));
    }
    owner(web, &mut body);
    let out = web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/ms/snapshot", &dict(body)).await.map_err(fail_of)?;
    let made = id(&out, "id");
    let to = if digits(&made) { snap_href(book, at, &made) } else { snaps_path(book, at) };
    Ok(Did { code: "ms_snapped", to, item: at.to_owned() })
}

async fn rename(web: &Web, who: &Caller, book: &str, at: &str, snap: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    let label = label_of(form)?;
    check_piece(web, who, book, at).await?;
    check_snap(web, who, at, snap).await?;
    let mut body = vec![("id", num(snap)), ("label", Value::str(label))];
    owner(web, &mut body);
    web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/ms/snapshot/rename", &dict(body)).await.map_err(|e| match &e {
        ApiFail::Refused(_, w) if w.starts_with("invalid_change") => (400, "ms_name_long"),
        _ => fail_of(e),
    })?;
    Ok(Did { code: "ms_snap_named", to: snap_href(book, at, snap), item: at.to_owned() })
}

async fn restore(web: &Web, who: &Caller, book: &str, at: &str, snap: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    let v = field(form, "v").filter(|v| digits(v)).ok_or((400, "bad_form"))?;
    check_piece(web, who, book, at).await?;
    check_snap(web, who, at, snap).await?;
    let mut body = vec![("id", num(snap)), ("expected_version", num(v))];
    owner(web, &mut body);
    let out = web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/ms/snapshot/restore", &dict(body)).await.map_err(fail_of)?;
    let code = if matches!(get(&out, "noop"), Some(Value::Bool(true))) { "ms_unchanged" } else { "ms_restored" };
    Ok(Did { code, to: ms::piece_path(book, at), item: at.to_owned() })
}

/// 스냅샷 쓰기 하나. `book` 은 원고, `at` 은 글, `snap` 은 스냅샷(지금 글 저장이면 빈 글자)이다.
pub(crate) async fn act(
    web: &Web,
    who: &Caller,
    name: &str,
    book: &str,
    at: &str,
    snap_id: &str,
    form: &[(String, String)],
) -> Result<Did, Fail> {
    match name {
        "ms_snap" => snap(web, who, book, at, form).await,
        "ms_snap_name" => rename(web, who, book, at, snap_id, form).await,
        "ms_restore" => restore(web, who, book, at, snap_id, form).await,
        _ => Err((501, "not_built")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_name_the_snapshot_and_link_to_it() {
        let x = Value::dict([
            ("id", Value::Int("12".into())),
            ("label", Value::str("")),
            ("taken_at", Value::str("2026-12-28T13:20:05+09:00")),
            ("chars", Value::int(1234)),
        ]);
        let r = row_of("900", "911", &x, Some("12"));
        assert_eq!(r.name(), "#12 이름 없음");
        assert_eq!(r.meta(), ["2026-12-28 13:20", "1,234자"]);
        assert_eq!(r.href, "/write/900/911/snapshots?snap=12");
        assert!(r.on);
        assert!(!row_of("900", "911", &x, Some("13")).on);
        assert_eq!(back("900", "911", "12"), "/write/900/911/snapshots?snap=12");
        assert_eq!(back("900", "911", ""), "/write/900/911/snapshots");
        assert_eq!(md_href("/write/1/2/snapshots?snap=3"), "/write/1/2/snapshots.md?snap=3");
        let form = vec![("label".to_owned(), "가".repeat(LABEL_MAX + 1))];
        assert_eq!(label_of(&form), Err((400, "ms_name_long")));
        assert_eq!(label_of(&[("label".to_owned(), "  첫 초고 ".to_owned())]), Ok("첫 초고"));
    }
}
