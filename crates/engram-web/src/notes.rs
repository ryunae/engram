//! 노트 손보기 화면(2026-12-28 옛 화면 `/notes/new`, `/item/N?old=`, `/tags` 에서 옮김)의 내용과 그리기.
//! 읽기는 `views::notes`, 쓰기는 `notes_write` 다. HTML 도 여기서 그린다(공용 부품은 `parts`).
//!
//! - 새 노트(`/notes/new`): 제목, 본문, 태그. 제목은 본문 첫 줄 `# 제목` 으로 들어간다(DB `core.title_line` 이 노트 제목으로 읽는다).
//!   본문 칸은 항목 고치기와 같은 공용 칸(`parts::body_area`)이라 그림과 파일을 붙여 넣는다.
//! - 버전 관리(`/items/N/versions`): 본문이 바뀐 버전 목록(같은 사람이 10분 안에 이어 쓴 버전은 가장 새 것 아래에 접는다), 고른
//!   버전(`?v=`)의 그때 글과 지금 글과의 비교(`&cmp=1`), 「이 버전으로 되돌리기」. 되돌리면 지금 글 위에 새 버전이 하나 더 생긴다.
//! - 태그(`/tags`): 쓴 수로 거르기(`?max=1`, `?max=4`), 고른 태그 합치기·이름 바꾸기·지우기(미리 보기 `?look=1` 뒤에 바꾸기),
//!   최근 작업 되돌리기, 합친 이름. 비슷한 이름 묶음과 「선택해서 추가」는 옛 화면에 남았다.

use engram_core::json::Value;
use maud::{Html, html};

use crate::doc::{Act, Chip, Mark, Pick, You, act_line, act_value, inline};
use crate::icons::{Icon, Size, icon};
use crate::parts::{act_button, body_area, chip_links, choice, field, hidden, link_row, pick_list};
use crate::role;
use crate::words;

pub const NEW_PATH: &str = "/notes/new";
pub const TAGS_PATH: &str = "/tags";
/// 버전 관리 주소의 끝(`/items/N/versions`).
pub const VERSIONS_END: &str = "/versions";
/// 버전 목록에 읽는 줄 수(API 의 끝).
pub const VERSIONS_TOP: usize = 200;
/// 같은 사람이 이어 쓴 버전을 접는 시간(초). 옛 화면(`VER_FOLD_SECS`)과 같다.
pub const FOLD_SECS: i64 = 600;
/// 태그 화면에 보이는 줄 수. 넘으면 수만 센다(쓴 수로 걸러 좁힌다).
pub const TAGS_TOP: usize = 400;
/// 한 번에 고르는 태그 수.
pub const PICK_MAX: usize = 200;
/// 태그 이름 길이(API `tag_names` 의 끝).
pub const TAG_NAME_MAX: usize = 60;
/// 걸러 보는 쓴 수(옛 화면과 같다).
pub const MAX_CHIPS: [u32; 2] = [1, 4];
/// 태그 작업(값, 글자). 「선택해서 추가」는 옛 화면에 남았다.
pub const TAG_WORK: [(&str, &str); 3] = [("merge", words::TAG_MERGE), ("rename", words::TAG_RENAME), ("delete", words::TAG_DELETE)];

pub fn versions_path(id: &str) -> String {
    format!("{}{id}{VERSIONS_END}", crate::views::item::PREFIX)
}

#[derive(Clone, Debug)]
pub enum NotesView {
    New(Box<NewNote>),
    Versions(Box<Versions>),
    Tags(Box<TagsView>),
}

impl NotesView {
    pub fn acts(&self) -> Vec<&Act> {
        match self {
            NotesView::New(n) => std::iter::once(&n.act).chain(n.up.as_ref()).collect(),
            NotesView::Versions(v) => v.shown.iter().flat_map(|s| &s.restore).collect(),
            NotesView::Tags(t) => t.preview.iter().flat_map(|p| &p.act).chain(t.ops.iter().flat_map(|o| &o.undo)).collect(),
        }
    }
}

/// 새 노트 양식. 거절되면 친 글을 그대로 다시 넣는다.
#[derive(Clone, Debug)]
pub struct NewNote {
    pub act: Act,
    /// 본문 칸에 그림과 파일을 붙여 넣는 길(`file_add`).
    pub up: Option<Act>,
    /// 한 번 쓰는 열쇠(같은 양식을 두 번 보내도 노트는 하나).
    pub key: String,
    pub title: String,
    pub body: String,
    pub tags: String,
}

/// 버전 관리 화면.
#[derive(Clone, Debug)]
pub struct Versions {
    pub id: String,
    pub title: String,
    /// 항목 화면.
    pub back: String,
    pub rows: Vec<VerRow>,
    pub shown: Option<Shown>,
}

/// 버전 한 줄. 같은 사람이 10분 안에 이어 쓴 버전은 가장 새 줄의 `folded` 에 든다.
#[derive(Clone, Debug)]
pub struct VerRow {
    pub v: String,
    pub href: String,
    pub at: String,
    pub who: String,
    pub chars: usize,
    /// 지금 본문의 버전.
    pub now: bool,
    /// 고른 버전.
    pub on: bool,
    pub folded: Vec<VerRow>,
}

/// 고른 버전 하나: 그때 글(읽기) 또는 지금 글과의 비교.
#[derive(Clone, Debug)]
pub struct Shown {
    pub v: String,
    pub at: String,
    pub who: String,
    /// 지금 본문의 버전이다(되돌리기와 비교가 없다).
    pub current: bool,
    pub cmp: bool,
    /// 읽기, 지금 글과 비교.
    pub chips: Vec<Chip>,
    pub body: String,
    pub body_html: String,
    /// 그때 글이 길어 앞만 보인다.
    pub cut: bool,
    pub pieces: Vec<VerPiece>,
    pub same: bool,
    pub restore: Option<Act>,
}

/// 비교 조각 하나: 그때 글 줄(빠진 곳)과 지금 글 줄(들어온 곳).
#[derive(Clone, Debug)]
pub struct VerPiece {
    /// 그때 글의 줄(1부터).
    pub line: usize,
    pub before: Vec<(Mark, String)>,
    pub after: Vec<(Mark, String)>,
}

/// 태그 화면.
#[derive(Clone, Debug)]
pub struct TagsView {
    /// 걸러 본 쓴 수(`?max=`).
    pub max: Option<u32>,
    pub chips: Vec<Chip>,
    pub rows: Vec<TagRow>,
    /// 다 보이지 못한 줄 수.
    pub more: usize,
    /// 고르는 양식(쓸 수 있는 사람에게만).
    pub form: Option<TagForm>,
    pub preview: Option<TagPreview>,
    pub ops: Vec<TagOp>,
    pub aliases: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct TagRow {
    pub tag: String,
    pub n: usize,
    pub notes: usize,
    pub tasks: usize,
    pub events: usize,
    pub protected: bool,
    pub on: bool,
}

/// 고른 것(미리 보기 뒤, 거절 뒤 다시 열 때 그대로).
#[derive(Clone, Debug, Default)]
pub struct TagForm {
    pub op: String,
    pub target: String,
}

/// 미리 보기: 바뀔 항목 수와 제목 몇 개, 바꾸기 단추(고른 것을 숨은 칸으로). 거절이면 그 까닭.
#[derive(Clone, Debug)]
pub struct TagPreview {
    pub line: String,
    pub count: usize,
    pub samples: Vec<String>,
    pub act: Option<Act>,
    pub fail: Option<&'static str>,
    /// 그만두고 돌아갈 곳(고른 것 없이).
    pub cancel: String,
}

/// 최근 태그 작업 한 줄.
#[derive(Clone, Debug)]
pub struct TagOp {
    pub id: String,
    pub line: String,
    pub n: usize,
    pub at: String,
    pub undone: bool,
    pub undo: Option<Act>,
}

// --- 읽은 값 ---

/// `2026-12-28T13:20:00.123+09:00` -> `2026-12-28 13:20`.
pub fn short_at(at: &str) -> String {
    match (at.get(..10), at.get(11..16)) {
        (Some(d), Some(t)) => format!("{d} {t}"),
        _ => at.to_owned(),
    }
}

/// 버전 줄을 접는다. `rows` 는 새것부터다. 같은 사람이 `FOLD_SECS` 안에 이어 쓴 줄은 그 묶음의 가장 새 줄 아래로 들어간다.
pub fn fold(rows: Vec<(VerRow, Option<i64>, String)>) -> Vec<VerRow> {
    let mut out: Vec<VerRow> = Vec::new();
    let mut head: Option<(Option<i64>, String)> = None;
    for (r, t, actor) in rows {
        if let Some((t0, a0)) = &head
            && *a0 == actor
            && t0.zip(t).is_some_and(|(a, b)| (a - b).abs() <= FOLD_SECS)
            && let Some(last) = out.last_mut()
        {
            last.folded.push(r);
            continue;
        }
        head = Some((t, actor));
        out.push(r);
    }
    out
}

/// API 비교의 답(`/item/version/compare`, `/ms/snapshot/compare` 의 `pieces` 와 같은 차례의 `marks`)을 그릴 조각들로.
pub fn pieces_of(c: &Value) -> Vec<VerPiece> {
    let list = |k: &str| match c {
        Value::Dict(m) => match m.get(k) {
            Some(Value::List(l)) => l.as_slice(),
            _ => &[],
        },
        _ => &[],
    };
    let marks = list("marks");
    list("pieces").iter().enumerate().map(|(i, p)| piece_of(p, marks.get(i).filter(|m| !matches!(m, Value::Null)))).collect()
}

/// API 비교 조각(`/item/version/compare` 의 `pieces`·`marks`) 하나를 그릴 조각으로. 줄 안 범위가 없으면 줄 전체가 빠지고 들어온다.
pub fn piece_of(p: &Value, marks: Option<&Value>) -> VerPiece {
    let s = |k: &str| match p {
        Value::Dict(m) => match m.get(k) {
            Some(Value::Str(x)) => x.clone(),
            _ => String::new(),
        },
        _ => String::new(),
    };
    let line = match p {
        Value::Dict(m) => match m.get("line") {
            Some(Value::Int(n)) => n.parse().unwrap_or(0),
            _ => 0,
        },
        _ => 0,
    };
    let spans = |k: &str| -> Option<Vec<(usize, usize)>> {
        let Some(Value::Dict(m)) = marks else { return None };
        let Some(Value::List(l)) = m.get(k) else { return None };
        l.iter()
            .map(|x| match x {
                Value::List(se) => match (se.first(), se.get(1)) {
                    (Some(Value::Int(a)), Some(Value::Int(b))) => Some((a.parse().ok()?, b.parse().ok()?)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    };
    let (before, after) = (s("before"), s("after"));
    VerPiece { line, before: marked(&before, spans("before"), Mark::Del), after: marked(&after, spans("after"), Mark::Ins) }
}

/// 글에 범위(글자 위치, 끝 제외)를 표시한 조각들. 범위가 없으면 글 전체가 `mark` 다.
fn marked(text: &str, spans: Option<Vec<(usize, usize)>>, mark: Mark) -> Vec<(Mark, String)> {
    if text.is_empty() {
        return Vec::new();
    }
    let Some(spans) = spans else { return vec![(mark, text.to_owned())] };
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut at = 0;
    for (s, e) in spans {
        let (s, e) = (s.min(chars.len()), e.min(chars.len()));
        if s < at || e < s {
            continue;
        }
        if s > at {
            out.push((Mark::Same, chars[at..s].iter().collect()));
        }
        if e > s {
            out.push((mark, chars[s..e].iter().collect()));
        }
        at = e;
    }
    if at < chars.len() {
        out.push((Mark::Same, chars[at..].iter().collect()));
    }
    out
}

// --- HTML ---

pub fn html(v: &NotesView, you: &You) -> Html {
    match v {
        NotesView::New(n) => new_html(n, you),
        NotesView::Versions(v) => versions_html(v, you),
        NotesView::Tags(t) => tags_html(t, you),
    }
}

fn can(a: &Act, you: &You) -> bool {
    you.can_write() && you.can(a.action)
}

fn new_html(n: &NewNote, you: &You) -> Html {
    html! {
        section.sec data-role=(role::NOTE_NEW) aria-labelledby="h-note-new" {
            div.nhd {
                h2 id="h-note-new" { (words::NOTE_NEW) }
                @if can(&n.act, you) {
                    div.acts {
                        a.b href=(crate::note_import::PATH) data-role=(role::NOTE_IMPORT) { (icon(Icon::Note, Size::Row)) span { (words::NI_TITLE) } }
                    }
                }
            }
            @if can(&n.act, you) {
                form.edit method="post" action=(n.act.path) data-role=(role::ITEM_EDIT) {
                    (hidden(&n.act))
                    input type="hidden" name="key" value=(n.key);
                    (field(words::ITEM_TITLE_LABEL, "title", &n.title, crate::views::item::TITLE_MAX, None, false))
                    (body_area(&n.body, n.up.as_ref().filter(|a| can(a, you))))
                    (field(words::ITEM_TAGS_LABEL, "tags", &n.tags, crate::views::item::TAGS_TEXT_MAX, Some(words::ITEM_TAGS_HINT), false))
                    div.acts {
                        button.b.p type="submit" data-role=(role::ACTION) data-action=(n.act.action.name) {
                            (icon(Icon::Accept, Size::Row)) span { (n.act.label()) }
                        }
                    }
                }
            } @else {
                p.empty { (words::reason(you.read_only.unwrap_or("human_only"))) }
            }
        }
    }
}

fn ver_line(r: &VerRow) -> Html {
    html! {
        div.vrow.on[r.on] data-role=(role::VERSION_ROW) data-v=(r.v) aria-current=[r.on.then_some("true")] {
            (link_row(&r.href, html! {
                span.rt {
                    b { (words::version_n(&r.v)) }
                    span.m {
                        span { (r.at) }
                        span.sep aria-hidden="true" { " | " }
                        span { (r.who) }
                        span.sep aria-hidden="true" { " | " }
                        span { (words::chars_n(r.chars)) }
                        @if r.now { span.sep aria-hidden="true" { " | " } span.now { (words::VERSION_NOW) } }
                    }
                }
            }))
        }
    }
}

fn versions_html(v: &Versions, you: &You) -> Html {
    let open = |r: &VerRow| r.folded.iter().any(|f| f.on);
    html! {
        // 고른 버전과 비교는 주소에 남긴다(다시 읽어도 같은 버전). 알림 칸(did, say)만 지운다
        div.notes data-role=(role::VERSIONS) data-id=(v.id) data-keep-query="v cmp" {
            header.ihd {
                span.ki { (icon(Icon::Later, Size::Row)) }
                div {
                    h1 { (words::VERSIONS) }
                    p.m { a.nm href=(v.back) { (v.title) } }
                }
            }
            @if let Some(s) = &v.shown {
                section.sec data-role=(role::VERSION) data-v=(s.v) data-mode=(if s.cmp { "compare" } else { "read" }) aria-labelledby="h-version" {
                    h2 id="h-version" {
                        (words::version_n(&s.v))
                        small { (s.at) " | " (s.who) }
                    }
                    @if !s.chips.is_empty() { (chip_links(&s.chips, role::VERSION)) }
                    @if s.cmp {
                        @if s.same {
                            p.empty { (words::VERSION_SAME) }
                        } @else {
                            (pieces_html(&s.pieces))
                        }
                    } @else if s.body_html.is_empty() {
                        p.empty { (words::VERSION_EMPTY_BODY) }
                    } @else {
                        div.md data-role=(role::ITEM_BODY) { (Html::from_already_escaped(s.body_html.clone())) }
                    }
                    @if s.cut { p.hint.warn { (icon(Icon::Warn, Size::Small)) span { (words::SEAM_FAIL) } } }
                    @if let Some(a) = s.restore.as_ref().filter(|a| can(a, you)) { div.acts { (act_button(a)) } }
                }
            }
            section.sec data-role=(role::SECTION) data-section=(role::VERSIONS) aria-labelledby="h-versions" {
                h2 id="h-versions" { (words::VERSION_BACK) small { (v.rows.iter().map(|r| 1 + r.folded.len()).sum::<usize>()) } }
                @if v.rows.is_empty() { p.empty { (words::VERSIONS_EMPTY) } }
                div.vrows {
                    @for r in &v.rows {
                        (ver_line(r))
                        @if !r.folded.is_empty() {
                            details.vfold open[open(r)] {
                                summary { (icon(Icon::Chev, Size::Small)) span { (words::version_fold(r.folded.len())) } }
                                @for f in &r.folded { (ver_line(f)) }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 비교 조각들(공용: 노트 버전 비교와 원고 스냅샷 비교). 조각마다 그때 글 줄(빠진 곳)과 지금 글 줄(들어온 곳)이다.
pub(crate) fn pieces_html(pieces: &[VerPiece]) -> Html {
    html! {
        div.diff.flow.vdiff {
            @for p in pieces {
                div.vpiece data-role=(role::VERSION_PIECE) data-line=(p.line) {
                    @if !p.before.is_empty() { p { span.vk { (words::VERSION_THEN) } (bits(&p.before)) } }
                    @if !p.after.is_empty() { p { span.vk { (words::VERSION_NOW) } (bits(&p.after)) } }
                }
            }
        }
    }
}

fn bits(b: &[(Mark, String)]) -> Html {
    html! {
        @for (m, t) in b {
            @match m {
                Mark::Same => span.cx { (t) },
                Mark::Del => del { span.vh { (words::PROPOSAL_DEL) } (t) },
                Mark::Ins => ins { span.vh { (words::PROPOSAL_INS) } (t) },
            }
        }
    }
}

fn tag_meta(r: &TagRow) -> Vec<String> {
    let mut m = vec![words::tag_items(r.n)];
    for (n, w) in [(r.notes, words::TAG_NOTES), (r.tasks, words::TAG_TASKS), (r.events, words::TAG_EVENTS)] {
        if n > 0 {
            m.push(format!("{w} {}", words::tag_n(n)));
        }
    }
    if r.protected {
        m.push(words::TAG_PROTECTED.to_owned());
    }
    m
}

fn tags_html(t: &TagsView, you: &You) -> Html {
    let work: Vec<(String, String)> = TAG_WORK.iter().map(|(k, w)| ((*k).to_owned(), (*w).to_owned())).collect();
    html! {
        // 거르기(max)는 주소에 남긴다
        div.notes data-role=(role::TAGS) data-keep-query="max" {
            @if let Some(p) = &t.preview {
                section.sec data-role=(role::TAG_PREVIEW) aria-labelledby="h-tag-preview" {
                    h2 id="h-tag-preview" { (words::TAG_PREVIEW) }
                    p { b { (p.line) } }
                    @match p.fail {
                        Some(code) => p.hint.warn { (icon(Icon::Warn, Size::Small)) span { (words::reason(code)) } },
                        None => {
                            p { (words::tag_count(p.count)) }
                            @if !p.samples.is_empty() { ul.samples { @for s in &p.samples { li { (s) } } } }
                        }
                    }
                    div.acts {
                        @if let Some(a) = p.act.as_ref().filter(|a| can(a, you)) {
                            form.act method="post" action=(a.path) {
                                (hidden(a))
                                button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                                    (icon(Icon::Accept, Size::Row)) span { (a.label()) }
                                }
                            }
                        }
                        a.b href=(p.cancel) { (icon(Icon::Reject, Size::Row)) span { (words::LINK_CLOSE) } }
                    }
                }
            }
            section.sec data-role=(role::SECTION) data-section=(role::TAGS) aria-labelledby="h-tags" {
            h2 id="h-tags" { (words::TAGS) small { (t.rows.len() + t.more) } }
            (chip_links(&t.chips, role::TAGS))
            @match &t.form {
                Some(f) => {
                    form.edit.tagf method="get" action=(TAGS_PATH) data-role=(role::TAG_FORM) {
                        @if let Some(m) = t.max { input type="hidden" name="max" value=(m); }
                        input type="hidden" name="look" value="1";
                        // 고를 태그가 길어도 작업 칸과 미리 보기 단추는 위에 붙어 다닌다(메일 앱의 고른 것 막대처럼)
                        div.tagbar {
                            div.two {
                                (choice(words::TAG_OP, "op", words::TAG_OP, &[crate::ledger::Choice { label: "", opts: work.clone() }], &f.op, true))
                                (field(words::TAG_TARGET, "to", &f.target, TAG_NAME_MAX, None, false))
                            }
                            div.acts {
                                button.b.p type="submit" data-role=(role::ACTION) data-action="tag_preview" {
                                    (icon(Icon::Search, Size::Row)) span { (words::TAG_PREVIEW) }
                                }
                            }
                        }
                        @let picks: Vec<Pick> = t.rows.iter().map(|r| Pick { name: "t", value: r.tag.clone(), label: r.tag.clone(), meta: tag_meta(r), on: r.on }).collect();
                        (pick_list(words::TAG_PICK, None, &picks, words::TAGS_EMPTY))
                    }
                }
                None => {
                    @if t.rows.is_empty() { p.empty { (words::TAGS_EMPTY) } }
                    div.frows {
                        @for r in &t.rows {
                            p.tagl { b { (r.tag) } span.m { (tag_meta(r).join(" | ")) } }
                        }
                    }
                }
            }
            @if t.more > 0 { p.more data-role=(role::MORE) { (words::more(t.more)) } }
            }
            @if !t.ops.is_empty() {
                section.sec data-role=(role::TAG_OPS) aria-labelledby="h-tag-ops" {
                    h2 id="h-tag-ops" { (words::TAG_OPS) small { (t.ops.len()) } }
                    div.frows {
                        @for o in &t.ops {
                            div.tagop data-role=(role::TAG_OP) data-id=(o.id) data-undone=[o.undone.then_some("1")] {
                                p.tl {
                                    span { (o.line) }
                                    span.m {
                                        span { (words::tag_items(o.n)) }
                                        span.sep aria-hidden="true" { " | " }
                                        span { (o.at) }
                                        @if o.undone { span.sep aria-hidden="true" { " | " } span { (words::TAG_UNDONE) } }
                                    }
                                }
                                @if let Some(a) = o.undo.as_ref().filter(|a| can(a, you)) { (act_button(a)) }
                            }
                        }
                    }
                }
            }
            @if !t.aliases.is_empty() {
                section.sec data-role=(role::TAG_ALIASES) aria-labelledby="h-tag-aliases" {
                    h2 id="h-tag-aliases" { (words::TAG_ALIASES) small { (t.aliases.len()) } }
                    ul.aliases { @for (a, to) in &t.aliases { li { (a) " -> " (to) } } }
                }
            }
        }
    }
}

// --- .json ---

fn chips_json(c: &[Chip]) -> Value {
    Value::List(
        c.iter()
            .map(|c| Value::dict([("label", Value::str(&c.label)), ("href", Value::str(&c.href)), ("on", Value::Bool(c.here))]))
            .collect(),
    )
}

fn ver_json(r: &VerRow) -> Value {
    Value::dict([
        ("role", Value::str(role::VERSION_ROW)),
        ("version", Value::str(&r.v)),
        ("href", Value::str(&r.href)),
        ("at", Value::str(&r.at)),
        ("who", Value::str(&r.who)),
        ("chars", Value::int(r.chars as i128)),
        ("now", Value::Bool(r.now)),
        ("folded", Value::List(r.folded.iter().map(ver_json).collect())),
    ])
}

pub(crate) fn pieces_json(pieces: &[VerPiece]) -> Value {
    Value::List(
        pieces
            .iter()
            .map(|p| Value::dict([("line", Value::int(p.line as i128)), ("before", bits_json(&p.before)), ("after", bits_json(&p.after))]))
            .collect(),
    )
}

fn bits_json(b: &[(Mark, String)]) -> Value {
    Value::List(b.iter().map(|(m, t)| Value::dict([("k", Value::str(m.code())), ("t", Value::str(t))])).collect())
}

pub fn to_json(v: &NotesView) -> Value {
    match v {
        NotesView::New(n) => Value::dict([
            ("role", Value::str(role::NOTE_NEW)),
            ("action", act_value(&n.act)),
            ("send", Value::List(["key", "title", "body", "tags"].iter().map(|k| Value::str(*k)).collect())),
            ("key", Value::str(&n.key)),
            ("title", Value::str(&n.title)),
            ("upload", n.up.as_ref().map_or(Value::Null, act_value)),
        ]),
        NotesView::Versions(v) => Value::dict([
            ("role", Value::str(role::VERSIONS)),
            ("id", Value::str(&v.id)),
            ("title", Value::str(&v.title)),
            ("item", Value::str(&v.back)),
            ("versions", Value::List(v.rows.iter().map(ver_json).collect())),
            (
                "shown",
                v.shown.as_ref().map_or(Value::Null, |s| {
                    Value::dict([
                        ("version", Value::str(&s.v)),
                        ("at", Value::str(&s.at)),
                        ("who", Value::str(&s.who)),
                        ("current", Value::Bool(s.current)),
                        ("mode", Value::str(if s.cmp { "compare" } else { "read" })),
                        ("tabs", chips_json(&s.chips)),
                        ("body", if s.cmp { Value::Null } else { Value::str(&s.body) }),
                        ("cut", Value::Bool(s.cut)),
                        ("same", Value::Bool(s.same)),
                        ("pieces", pieces_json(&s.pieces)),
                        ("restore", s.restore.as_ref().map_or(Value::Null, act_value)),
                    ])
                }),
            ),
        ]),
        NotesView::Tags(t) => Value::dict([
            ("role", Value::str(role::TAGS)),
            ("max", t.max.map_or(Value::Null, |m| Value::int(m.into()))),
            ("filters", chips_json(&t.chips)),
            (
                "tags",
                Value::List(
                    t.rows
                        .iter()
                        .map(|r| {
                            Value::dict([
                                ("tag", Value::str(&r.tag)),
                                ("n", Value::int(r.n as i128)),
                                ("notes", Value::int(r.notes as i128)),
                                ("tasks", Value::int(r.tasks as i128)),
                                ("events", Value::int(r.events as i128)),
                                ("protected", Value::Bool(r.protected)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("more", Value::int(t.more as i128)),
            ("preview_get", Value::str(format!("{TAGS_PATH}?look=1&op=merge|rename|delete&to=&t="))),
            (
                "preview",
                t.preview.as_ref().map_or(Value::Null, |p| {
                    Value::dict([
                        ("line", Value::str(&p.line)),
                        ("count", Value::int(p.count as i128)),
                        ("samples", Value::List(p.samples.iter().map(Value::str).collect())),
                        ("error", p.fail.map_or(Value::Null, Value::str)),
                        ("apply", p.act.as_ref().map_or(Value::Null, act_value)),
                    ])
                }),
            ),
            (
                "ops",
                Value::List(
                    t.ops
                        .iter()
                        .map(|o| {
                            Value::dict([
                                ("id", Value::str(&o.id)),
                                ("line", Value::str(&o.line)),
                                ("n", Value::int(o.n as i128)),
                                ("at", Value::str(&o.at)),
                                ("undone", Value::Bool(o.undone)),
                                ("undo", o.undo.as_ref().map_or(Value::Null, act_value)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "aliases",
                Value::List(t.aliases.iter().map(|(a, to)| Value::dict([("alias", Value::str(a)), ("tag", Value::str(to))])).collect()),
            ),
        ]),
    }
}

// --- .md ---

fn ver_md(out: &mut String, r: &VerRow, indent: &str) {
    let now = if r.now { format!(" ({})", words::VERSION_NOW) } else { String::new() };
    out.push_str(&format!(
        "{indent}- [{}]({}){now} | {} | {} | {}\n",
        words::version_n(&r.v),
        md_href(&r.href),
        r.at,
        inline(&r.who),
        words::chars_n(r.chars)
    ));
    for f in &r.folded {
        ver_md(out, f, "  ");
    }
}

/// 화면 주소의 .md 짝(`/items/7/versions?v=3` -> `/items/7/versions.md?v=3`).
fn md_href(h: &str) -> String {
    match h.split_once('?') {
        Some((p, q)) => format!("{p}.md?{q}"),
        None => format!("{h}.md"),
    }
}

pub(crate) fn pieces_md(out: &mut String, pieces: &[VerPiece]) {
    for p in pieces {
        out.push_str(&format!("- {}:\n", p.line));
        if !p.before.is_empty() {
            out.push_str(&format!("  - {}: {}\n", words::VERSION_THEN, bits_md(&p.before)));
        }
        if !p.after.is_empty() {
            out.push_str(&format!("  - {}: {}\n", words::VERSION_NOW, bits_md(&p.after)));
        }
    }
    out.push('\n');
}

fn bits_md(b: &[(Mark, String)]) -> String {
    b.iter()
        .map(|(m, t)| match m {
            Mark::Same => inline(t),
            Mark::Del => format!("~~{}~~", inline(t)),
            Mark::Ins => format!("**{}**", inline(t)),
        })
        .collect()
}

pub fn to_md(v: &NotesView) -> String {
    match v {
        NotesView::New(n) => {
            let mut out = format!("## {}\n\n", words::NOTE_NEW);
            out.push_str(&format!("{} (key={}, title, body, tags)\n", act_line(&n.act).trim_end(), n.key));
            if let Some(a) = &n.up {
                out.push_str(&format!("{} (multipart `file`)\n", act_line(a).trim_end()));
            }
            out.push('\n');
            out
        }
        NotesView::Versions(v) => {
            let mut out = format!("## {} | {}\n\n[{}]({}.md)\n\n", inline(&v.title), words::VERSIONS, inline(&v.title), v.back);
            if let Some(s) = &v.shown {
                out.push_str(&format!("### {} | {} | {}\n\n", words::version_n(&s.v), s.at, inline(&s.who)));
                for c in &s.chips {
                    out.push_str(&format!("- [{}]({})\n", c.label, md_href(&c.href)));
                }
                if !s.chips.is_empty() {
                    out.push('\n');
                }
                if s.cmp {
                    if s.same {
                        out.push_str(&format!("{}\n\n", words::VERSION_SAME));
                    }
                    pieces_md(&mut out, &s.pieces);
                } else if !s.body.trim().is_empty() {
                    out.push_str(&format!("{}\n\n", s.body.trim_end()));
                }
                if let Some(a) = &s.restore {
                    out.push_str(&format!("{}\n", act_line(a)));
                }
            }
            out.push_str(&format!("### {}\n\n", words::VERSIONS));
            if v.rows.is_empty() {
                out.push_str(&format!("{}\n", words::VERSIONS_EMPTY));
            }
            for r in &v.rows {
                ver_md(&mut out, r, "");
            }
            out.push('\n');
            out
        }
        NotesView::Tags(t) => {
            let mut out = format!("## {}\n\n", words::TAGS);
            let chips: Vec<String> = t
                .chips
                .iter()
                .map(|c| if c.here { format!("**{}**", c.label) } else { format!("[{}]({})", c.label, md_href(&c.href)) })
                .collect();
            out.push_str(&format!("{}\n\n", chips.join(" | ")));
            if let Some(p) = &t.preview {
                out.push_str(&format!("### {}\n\n{}\n\n", words::TAG_PREVIEW, inline(&p.line)));
                match p.fail {
                    Some(code) => out.push_str(&format!("> {} ({code})\n\n", words::reason(code))),
                    None => {
                        out.push_str(&format!("{}\n\n", words::tag_count(p.count)));
                        for s in &p.samples {
                            out.push_str(&format!("- {}\n", inline(s)));
                        }
                    }
                }
                if let Some(a) = &p.act {
                    out.push_str(&act_line(a));
                }
                out.push('\n');
            }
            out.push_str(&format!(
                "- {}: `GET {TAGS_PATH}?look=1&op=merge|rename|delete&to=<{}>&t=<{}>`\n\n",
                words::TAG_PREVIEW,
                words::TAG_TARGET,
                words::TAGS
            ));
            if t.rows.is_empty() {
                out.push_str(&format!("{}\n\n", words::TAGS_EMPTY));
            }
            for r in &t.rows {
                out.push_str(&format!("- {} | {}\n", inline(&r.tag), tag_meta(r).join(" | ")));
            }
            if t.more > 0 {
                out.push_str(&format!("\n{}\n", words::more(t.more)));
            }
            out.push('\n');
            if !t.ops.is_empty() {
                out.push_str(&format!("### {}\n\n", words::TAG_OPS));
                for o in &t.ops {
                    let undone = if o.undone { format!(" | {}", words::TAG_UNDONE) } else { String::new() };
                    out.push_str(&format!("- {} | {} | {}{undone}\n", inline(&o.line), words::tag_n(o.n), o.at));
                    if let Some(a) = &o.undo {
                        out.push_str(&format!("  {}", act_line(a)));
                    }
                }
                out.push('\n');
            }
            if !t.aliases.is_empty() {
                out.push_str(&format!("### {}\n\n", words::TAG_ALIASES));
                for (a, to) in &t.aliases {
                    out.push_str(&format!("- {} -> {}\n", inline(a), inline(to)));
                }
                out.push('\n');
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(v: &str) -> VerRow {
        VerRow {
            v: v.into(),
            href: String::new(),
            at: String::new(),
            who: String::new(),
            chars: 1,
            now: false,
            on: false,
            folded: Vec::new(),
        }
    }

    /// 옛 화면과 같다: 같은 사람이 10분 안에 이어 쓴 버전은 가장 새 줄 아래로 접고, 사람이 바뀌거나 10분을 넘으면 새 줄이다.
    #[test]
    fn versions_fold_like_the_old_screen() {
        let at = |hm: i64| Some(hm * 60);
        let rows = vec![
            (row("7"), at(631), "me".to_owned()),
            (row("6"), at(630), "me".to_owned()),
            (row("5"), at(621), "me".to_owned()),
            (row("4"), at(620), "me".to_owned()),
            (row("3"), at(619), "bot".to_owned()),
            (row("2"), at(618), "me".to_owned()),
            (row("1"), at(540), "me".to_owned()),
        ];
        let got = fold(rows);
        let heads: Vec<&str> = got.iter().map(|r| r.v.as_str()).collect();
        assert_eq!(heads, ["7", "4", "3", "2", "1"]);
        assert_eq!(got[0].folded.iter().map(|r| r.v.as_str()).collect::<Vec<_>>(), ["6", "5"]);
    }

    #[test]
    fn marks_split_text_by_char_spans() {
        assert_eq!(
            marked("가나다라", Some(vec![(1, 3)]), Mark::Del),
            vec![(Mark::Same, "가".into()), (Mark::Del, "나다".into()), (Mark::Same, "라".into())]
        );
        assert_eq!(marked("가나", None, Mark::Ins), vec![(Mark::Ins, "가나".into())]);
        assert_eq!(marked("", None, Mark::Ins), vec![]);
        // 어긋난 범위는 건너뛴다
        assert_eq!(marked("가나", Some(vec![(1, 9), (0, 1)]), Mark::Del), vec![(Mark::Same, "가".into()), (Mark::Del, "나".into())]);
        assert_eq!(short_at("2026-12-28T13:20:00.123+09:00"), "2026-12-28 13:20");
        assert_eq!(md_href("/items/7/versions?v=3&cmp=1"), "/items/7/versions.md?v=3&cmp=1");
    }
}
