//! 노트 목록(`/notes`). 옛 화면의 노트 목록(옛 화면 `pages/notes.rs` 의 목록, `pages/note_tree.rs` 의 나무)을 옮겼다(2026-12-29).
//! 읽기는 `crate::views::note_list` 다. 여기는 그 내용과 HTML, .md, .json 이다.
//!
//! 위에서 아래로: 머리(이름과 수, 태그, 새 노트), 찾기 칸, 쓴 사람 칩(내 글, 봇 글, 전체), 정렬 칩, 거르기 묶음(태그 칩, 영역, 프로젝트,
//! 틀, 기간), 최근 노트 묶음(오늘 노트와 최근 연 노트), 노트 줄, 「n개 더」, 끊긴 링크 묶음(거르지 않은 목록에서만), 옛 화면 링크 줄.
//! 옛 화면 나무의 가지는 칩과 고르기로 옮겼다: 영역과 프로젝트, 틀, 정리 안 됨은 거르기 고르기, 태그는 태그 칩, 봇이 쓴 글은 쓴 사람 칩,
//! 고정은 고정 태그 칩(고정 노트는 어느 정렬에서나 맨 위다), 오늘과 최근은 최근 노트 묶음이다.

use engram_core::json::Value;
use engram_core::py::urlencode;
use maud::{Html, html};

use crate::doc::{Chip, Row, You};
use crate::icons::{Icon, Size, icon};
use crate::ledger::Choice;
use crate::parts;
use crate::{role, words};

pub const PATH: &str = "/notes";
/// 한 번에 더 보이는 줄 수.
pub const STEP: usize = 50;
/// 한 화면에 보이는 줄의 끝(옛 화면과 같다).
pub const MAX: usize = 1000;
/// API 가 한 번에 주는 줄 수.
pub const CHUNK: usize = 200;
/// 정렬(주소 `sort`, API `sort`). 첫째가 기본이고 찾는 중에는 기본이 잘 맞는 순서(관련 순)다.
pub const SORTS: [(&str, &str); 4] = [
    ("made", words::NOTES_SORT_MADE),
    ("edited", words::NOTES_SORT_EDITED),
    ("title", words::NOTES_SORT_TITLE),
    ("links", words::NOTES_SORT_LINKS),
];
/// 쓴 사람(주소 `who`). 비면 내 글(API `by=주인`), `bot` 은 봇 글(`not_by=주인`), `all` 은 가르지 않는다.
pub const WHO: [(&str, &str); 3] = [("", words::NOTES_MINE), ("bot", words::NOTES_BOT), ("all", words::NOTES_ALL)];
/// 노트의 갈래 태그. 태그 칩의 맨 앞에 선다(옛 화면 `NOTE_CHIPS`).
pub const KIND_TAGS: [&str; 2] = ["메모", "지식"];
/// 칩으로 따로 세우지 않는 갈래 태그(회고는 회고 화면, 작업일지는 기록이다. 옛 화면 `NOTE_TYPES`).
const KIND_SKIP: [&str; 2] = ["회고", "작업일지"];
/// 펼쳐 두는 태그 수와, 그 뒤에 더 세우는 태그의 최소 쓴 수(옛 화면과 같다).
pub const TOP_TAGS: usize = 12;
pub const MORE_MIN: usize = 5;
/// 태그 칩 수의 끝. 넘는 것은 태그 화면에서 본다.
pub const TAG_CHIPS_MAX: usize = 40;
/// 주소에 싣는 태그 수와 길이의 끝.
pub const TAGS_MAX: usize = 10;
pub const TAG_MAX: usize = 60;
/// 찾는 말 길이 끝(API 와 같다).
pub const QUERY_MAX: usize = 200;
/// web.js 가 알림 칸을 지울 때 남기는 주소 칸.
pub const KEEP_QUERY: &str = "q n who sort tag area project type from to";
/// 노트 줄 링크에 싣는 「이 목록에서 열었다」(옛 화면과 같은 모양): 목록의 물음마다 `in=이름:값`, 기본 목록은 `in=all`.
/// 넓은 화면(1200 이상) 노트 화면이 왼쪽 칸에 같은 목록을 다시 읽는다(`views::note_list::side`).
pub const IN: &str = "in";
pub const IN_ALL: &str = "all";
/// 마지막으로 노트를 연 목록(`in` 값들을 주소 모양으로). 노트 화면 안에서 옮겨도(고치기, 저장, 본문 링크) 왼쪽 칸이 그 목록에 머문다.
/// 노트 화면에만 보낸다(Path=/items). 브라우저를 닫으면 사라진다.
pub const IN_COOKIE: &str = "engram-notes-in";
/// 쿠키에 담는 `in` 값 길이의 끝. 넘으면 담지 않는다(기본 목록이다).
pub const IN_COOKIE_MAX: usize = 2000;

/// 화면이 받는 물음(주소). 모르는 값은 빼고 읽는다(옛 북마크).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub q: String,
    pub who: &'static str,
    pub sort: Option<&'static str>,
    pub tags: Vec<String>,
    pub area: String,
    pub project: String,
    pub typ: String,
    pub from: String,
    pub to: String,
    pub n: usize,
    /// 날짜 칸을 못 읽었다(그 칸은 빼고 거른다).
    pub bad_day: bool,
}

impl Ask {
    pub fn searching(&self) -> bool {
        !self.q.is_empty()
    }

    /// 거르기 수(태그, 영역, 프로젝트, 틀, 기간). 거르기 묶음 머리에 적는다.
    pub fn narrowing(&self) -> usize {
        self.tags.len()
            + usize::from(!self.area.is_empty())
            + usize::from(!self.project.is_empty())
            + usize::from(!self.typ.is_empty())
            + usize::from(!self.from.is_empty() || !self.to.is_empty())
    }

    /// 아무것도 거르지 않은 목록(쓴 사람과 정렬은 거르기가 아니다).
    pub fn plain(&self) -> bool {
        !self.searching() && self.narrowing() == 0
    }

    /// 물음의 칸들(줄 수는 뺀다). 기본값(내 글, 기본 정렬)은 적지 않는다.
    fn pairs(&self) -> Vec<(&'static str, &str)> {
        let mut p: Vec<(&str, &str)> = Vec::new();
        if !self.q.is_empty() {
            p.push(("q", &self.q));
        }
        if !self.who.is_empty() {
            p.push(("who", self.who));
        }
        if let Some(s) = self.sort {
            p.push(("sort", s));
        }
        for t in &self.tags {
            p.push(("tag", t));
        }
        for (k, v) in [("area", &self.area), ("project", &self.project), ("type", &self.typ), ("from", &self.from), ("to", &self.to)] {
            if !v.is_empty() {
                p.push((k, v));
            }
        }
        p
    }

    /// 이 화면 주소. 기본값(내 글, 기본 정렬, 50개)은 적지 않는다.
    pub fn href(&self) -> String {
        let mut p = self.pairs();
        let n = self.n.to_string();
        if self.n > STEP {
            p.push(("n", &n));
        }
        if p.is_empty() { PATH.to_owned() } else { format!("{PATH}?{}", urlencode(&p)) }
    }

    /// 이 목록의 `in` 값들(`이름:값`, 기본 목록은 `all`). 줄 수는 싣지 않는다(노트 화면 왼쪽 칸은 앞 50줄이다).
    pub fn ins(&self) -> Vec<String> {
        let p = self.pairs();
        if p.is_empty() { vec![IN_ALL.to_owned()] } else { p.iter().map(|(k, v)| format!("{k}:{v}")).collect() }
    }

    /// 이 목록에서 여는 노트 주소(`/items/7?in=tag:메모&in=who:bot`).
    pub fn note_href(&self, id: &str) -> String {
        format!("{}{id}?{}", crate::views::item::PREFIX, in_query(&self.ins()))
    }

    /// 쪽 수를 처음으로 돌린 같은 물음(칩을 누르면 처음 50개부터 본다).
    pub fn fresh(&self) -> Ask {
        Ask { n: STEP, ..self.clone() }
    }

    /// 거르기 양식이 함께 보낼 숨은 칸(찾는 말, 쓴 사람, 정렬, 태그).
    pub fn keep_for_filter(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        if !self.q.is_empty() {
            out.push(("q", self.q.clone()));
        }
        if !self.who.is_empty() {
            out.push(("who", self.who.to_owned()));
        }
        if let Some(s) = self.sort {
            out.push(("sort", s.to_owned()));
        }
        out.extend(self.tags.iter().map(|t| ("tag", t.clone())));
        out
    }

    /// 찾기 양식이 함께 보낼 숨은 칸(쓴 사람, 태그, 거르기). 새로 찾으면 정렬은 싣지 않아 잘 맞는 순서로 시작한다(옛 화면과 같다).
    pub fn keep_for_find(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        if !self.who.is_empty() {
            out.push(("who", self.who.to_owned()));
        }
        out.extend(self.tags.iter().map(|t| ("tag", t.clone())));
        for (k, v) in [("area", &self.area), ("project", &self.project), ("type", &self.typ), ("from", &self.from), ("to", &self.to)] {
            if !v.is_empty() {
                out.push((k, v.clone()));
            }
        }
        out
    }
}

/// `in` 값들을 주소 모양으로(`in=tag%3A메모&in=who%3Abot`). 쿠키에도 이 모양으로 담는다.
pub fn in_query(ins: &[String]) -> String {
    urlencode(&ins.iter().map(|v| (IN, v.as_str())).collect::<Vec<_>>())
}

/// 거르기 묶음의 고르기 칸과 날짜 칸.
#[derive(Clone, Debug, Default)]
pub struct Filter {
    pub areas: Vec<Choice>,
    pub projects: Vec<Choice>,
    pub types: Vec<Choice>,
    pub area: String,
    pub project: String,
    pub typ: String,
    pub from: String,
    pub to: String,
    pub keep: Vec<(&'static str, String)>,
    /// 거르기(영역, 프로젝트, 틀, 기간)만 뺀 주소. 건 것이 없으면 없다.
    pub clear: Option<String>,
}

/// 끊긴 링크 한 줄: 없는 이름이나 없는 절, 부른 노트들.
#[derive(Clone, Debug)]
pub struct Broken {
    pub name: String,
    /// 이름을 누르면 갈 곳(절이면 대상 노트, 이름이면 `/open`). `#번호` 는 글자만이다.
    pub href: Option<String>,
    pub n: usize,
    /// 부른 노트(제목, 주소). 20개까지다.
    pub callers: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct NoteList {
    pub ask: Ask,
    /// 지금 목록의 노트 수.
    pub total: usize,
    pub who: Vec<Chip>,
    pub sort: Vec<Chip>,
    pub tags: Vec<Chip>,
    pub filter: Filter,
    pub rows: Vec<Row>,
    pub empty: &'static str,
    /// 「50개 더」 주소. 1000개에 이르면 없고 `cap` 이 선다.
    pub more_href: Option<String>,
    pub more: usize,
    pub cap: bool,
    pub today: Vec<Row>,
    pub recent: Vec<Row>,
    pub broken: Vec<Broken>,
    /// 새 노트 주소(쓸 수 있는 사람에게만). 태그 하나로 거른 목록이면 그 태그를 달고 연다.
    pub new_href: Option<String>,
}

/// 날짜 칸(`2026-12-29`). 못 읽으면 None.
pub fn day_of(v: &str) -> Option<jiff::civil::Date> {
    (v.len() == 10).then(|| v.parse().ok()).flatten()
}

/// 태그 칩을 세운다. `counts` 는 지금 목록의 태그 수(많은 순), `on` 은 건 태그다.
/// 갈래 태그(메모, 지식)가 맨 앞, 그다음 많이 쓴 12개, 그 뒤는 5번 넘게 쓴 것이다. 건 태그는 늘 서고 앞에 둔다.
pub fn tag_chips(ask: &Ask, counts: &[(String, usize)]) -> Vec<Chip> {
    let n_of = |t: &str| counts.iter().find(|(x, _)| x == t).map(|(_, n)| *n);
    let has = |t: &str| ask.tags.iter().any(|x| x == t);
    let mut names: Vec<&str> = KIND_TAGS.iter().copied().filter(|t| n_of(t).is_some_and(|n| n > 0) || has(t)).collect();
    let rest: Vec<&(String, usize)> =
        counts.iter().filter(|(t, _)| !KIND_TAGS.contains(&t.as_str()) && !KIND_SKIP.contains(&t.as_str())).collect();
    names.extend(rest.iter().take(TOP_TAGS).map(|(t, _)| t.as_str()));
    names.extend(rest.iter().skip(TOP_TAGS).filter(|(_, n)| *n >= MORE_MIN).map(|(t, _)| t.as_str()));
    names.truncate(TAG_CHIPS_MAX);
    for t in &ask.tags {
        if !names.contains(&t.as_str()) {
            names.push(t);
        }
    }
    let (on, off): (Vec<&str>, Vec<&str>) = names.into_iter().partition(|t| has(t));
    on.into_iter()
        .chain(off)
        .map(|t| {
            let mut a = ask.fresh();
            if has(t) {
                a.tags.retain(|x| x != t);
            } else {
                a.tags.push(t.to_owned());
            }
            Chip { code: "tag", label: t.to_owned(), count: n_of(t), href: a.href(), here: has(t) }
        })
        .collect()
}

/// 쓴 사람 칩. 주인 이름표를 모르면 가를 수 없어 세우지 않는다.
pub fn who_chips(ask: &Ask) -> Vec<Chip> {
    WHO.iter()
        .map(|(code, label)| Chip {
            code: if code.is_empty() { "mine" } else { code },
            label: (*label).to_owned(),
            count: None,
            href: Ask { who: code, ..ask.fresh() }.href(),
            here: ask.who == *code,
        })
        .collect()
}

/// 정렬 칩. 찾는 중이면 첫 칩이 관련 순(정렬 없음)이고 만든 순은 그다음이다.
pub fn sort_chips(ask: &Ask) -> Vec<Chip> {
    let mut out = Vec::new();
    if ask.searching() {
        out.push(Chip {
            code: "hit",
            label: words::NOTES_SORT_HIT.to_owned(),
            count: None,
            href: Ask { sort: None, ..ask.fresh() }.href(),
            here: ask.sort.is_none(),
        });
    }
    for (i, (code, label)) in SORTS.iter().enumerate() {
        // 찾지 않을 때 만든 순은 기본이라 주소에 적지 않는다
        let sort = if i == 0 && !ask.searching() { None } else { Some(*code) };
        out.push(Chip { code, label: (*label).to_owned(), count: None, href: Ask { sort, ..ask.fresh() }.href(), here: ask.sort == sort });
    }
    out
}

pub fn html(v: &NoteList, you: &You) -> Html {
    let a = &v.ask;
    let on = a.narrowing();
    let find_id = "q-notes";
    html! {
        section.sec.nlist data-role=(role::NOTE_LIST) data-keep-query=(KEEP_QUERY) aria-labelledby="h-notes" {
            div.nhd {
                h2 id="h-notes" { (words::NOTES_TITLE) small { (v.total) } }
                div.acts {
                    a.b href=(crate::notes::TAGS_PATH) { (icon(Icon::Edit, Size::Row)) span { (words::TAGS) } }
                    a.b href=(crate::note_types::PATH) data-role=(role::TYPES) { (icon(Icon::Edit, Size::Row)) span { (words::TY_TITLE) } }
                    @if let Some(h) = &v.new_href {
                        a.b.p href=(h) data-role=(role::NOTE_NEW) { (icon(Icon::Add, Size::Row)) span { (words::NOTE_NEW) } }
                    }
                }
            }
            form method="get" action=(PATH) role="search" {
                @for (k, val) in a.keep_for_find() { input type="hidden" name=(k) value=(val); }
                (parts::search_field(find_id, words::NOTES_FIND, false, &a.q, Some(words::NOTES_FIND), QUERY_MAX, words::FIND_BUTTON))
            }
            // 쓴 사람 칩과 정렬 칩은 한 줄(공용 .rail): 폰은 옆으로 밀어 보고 목록이 첫 화면 위쪽에 오게 한다
            div.rail {
                @if !v.who.is_empty() {
                    nav aria-label=(words::NOTES_WHO) { (parts::chip_links(&v.who, role::NOTE_WHO)) }
                }
                nav aria-label=(words::NOTES_SORT) { (parts::chip_links(&v.sort, role::NOTE_SORT)) }
            }
            div data-role=(role::NOTE_FILTER) {
                (parts::bunch("filter", words::NOTES_FILTER, &if on > 0 { on.to_string() } else { String::new() }, None, on > 0 || a.bad_day, filter_html(v)))
            }
            @if !v.today.is_empty() || !v.recent.is_empty() {
                div data-role=(role::NOTE_RECENT) {
                    (parts::bunch("recent", words::NOTES_NEAR, &(v.today.len() + v.recent.len()).to_string(), None, false, html! {
                        @let both = !v.today.is_empty() && !v.recent.is_empty();
                        @if !v.today.is_empty() {
                            @if both { h3 data-role=(role::GROUP) { (words::NOTES_TODAY) } }
                            div.rows.nt { @for r in &v.today { (parts::row(r, you)) } }
                        }
                        @if !v.recent.is_empty() {
                            @if both { h3 data-role=(role::GROUP) { (words::NOTES_RECENT) } }
                            div.rows.nt { @for r in &v.recent { (parts::row(r, you)) } }
                        }
                    }))
                }
            }
            @if v.rows.is_empty() {
                p.empty { (v.empty) }
            } @else {
                div.rows.nt { @for r in &v.rows { (parts::row(r, you)) } }
            }
            @if let Some(h) = &v.more_href {
                p.more data-role=(role::MORE) { a.b href=(h) { (icon(Icon::Chev, Size::Row)) span { (words::more_link(v.more)) } } }
            }
            @if v.cap { p.hint data-role=(role::MORE) { (words::FIND_CAP) } }
            @if !v.broken.is_empty() {
                div data-role=(role::NOTE_BROKEN) {
                    (parts::bunch("broken", words::NOTES_BROKEN, &v.broken.len().to_string(), None, false, html! {
                        div.brk { @for b in &v.broken { (broken_line(b)) } }
                    }))
                }
            }
        }
    }
}

fn filter_html(v: &NoteList) -> Html {
    let f = &v.filter;
    html! {
        div.edit {
            @if !v.tags.is_empty() {
                div.fld {
                    span.lb { (words::NOTES_TAGS) }
                    (parts::chip_links(&v.tags, role::NOTE_TAGS))
                }
            }
            form.edit method="get" action=(PATH) {
                @for (k, val) in &f.keep { input type="hidden" name=(k) value=(val); }
                div.two {
                    (parts::choice(words::NOTES_AREA, "area", words::NOTES_AREA_ALL, &f.areas, &f.area, false))
                    (parts::choice(words::NOTES_PROJECT, "project", words::NOTES_PROJECT_ALL, &f.projects, &f.project, false))
                }
                div.two {
                    (parts::choice(words::NOTES_TYPE, "type", words::NOTES_TYPE_ALL, &f.types, &f.typ, false))
                }
                div.two {
                    (parts::field_in(words::NOTES_FROM, "from", &f.from, 10, None, false, None))
                    (parts::field_in(words::NOTES_TO, "to", &f.to, 10, None, false, None))
                }
                @if v.ask.bad_day { p.hint { (icon(Icon::Warn, Size::Small)) span { (words::NOTES_BAD_DAY) } } }
                div.acts {
                    button.b.p type="submit" { (icon(Icon::Search, Size::Row)) span { (words::NOTES_FILTER) } }
                    @if let Some(h) = &f.clear { a.b href=(h) { (icon(Icon::Reject, Size::Row)) span { (words::NOTES_CLEAR) } } }
                }
            }
        }
    }
}

fn broken_line(b: &Broken) -> Html {
    html! {
        div.bl data-role=(role::NOTE_BROKEN_ROW) {
            p.bn {
                @if let Some(h) = &b.href { a.tl href=(h) { (b.name) } } @else { span { (b.name) } }
                span.m { (b.n) }
            }
            p.bc {
                @for (i, (t, h)) in b.callers.iter().enumerate() {
                    @if i > 0 { span.sep aria-hidden="true" { " | " } }
                    a.tl href=(h) { (t) }
                }
                @if b.n > b.callers.len() { span.sep aria-hidden="true" { " | " } span.m { (words::notes_broken_rest(b.n - b.callers.len())) } }
            }
        }
    }
}

fn chips_json(c: &[Chip]) -> Value {
    Value::List(
        c.iter()
            .map(|c| {
                Value::dict([
                    ("code", Value::str(c.code)),
                    ("label", Value::str(&c.label)),
                    ("count", c.count.map_or(Value::Null, |n| Value::int(n as i128))),
                    ("href", Value::str(&c.href)),
                    ("here", Value::Bool(c.here)),
                ])
            })
            .collect(),
    )
}

fn choices_json(c: &[Choice]) -> Value {
    Value::List(
        c.iter().flat_map(|g| g.opts.iter()).map(|(v, t)| Value::dict([("value", Value::str(v)), ("label", Value::str(t))])).collect(),
    )
}

fn opt(s: &str) -> Value {
    if s.is_empty() { Value::Null } else { Value::str(s) }
}

pub fn to_json(v: &NoteList) -> Value {
    let a = &v.ask;
    let f = &v.filter;
    let rows = |r: &[Row]| Value::List(r.iter().map(crate::doc::row_json).collect());
    Value::dict([
        ("type", Value::str("note_list")),
        ("total", Value::int(v.total as i128)),
        ("q", opt(&a.q)),
        ("who", Value::str(if a.who.is_empty() { "mine" } else { a.who })),
        ("sort", a.sort.map_or(Value::Null, Value::str)),
        ("tags", Value::List(a.tags.iter().map(Value::str).collect())),
        (
            "filter",
            Value::dict([
                ("area", opt(&f.area)),
                ("project", opt(&f.project)),
                ("type", opt(&f.typ)),
                ("from", opt(&f.from)),
                ("to", opt(&f.to)),
                ("bad_day", Value::Bool(a.bad_day)),
                ("areas", choices_json(&f.areas)),
                ("projects", choices_json(&f.projects)),
                ("types", choices_json(&f.types)),
                ("clear", f.clear.as_deref().map_or(Value::Null, Value::str)),
            ]),
        ),
        ("who_chips", chips_json(&v.who)),
        ("sort_chips", chips_json(&v.sort)),
        ("tag_chips", chips_json(&v.tags)),
        ("rows", rows(&v.rows)),
        ("empty", Value::str(v.empty)),
        ("more_href", v.more_href.as_deref().map_or(Value::Null, Value::str)),
        ("cap", Value::Bool(v.cap)),
        ("today", rows(&v.today)),
        ("recent", rows(&v.recent)),
        (
            "broken",
            Value::List(
                v.broken
                    .iter()
                    .map(|b| {
                        Value::dict([
                            ("name", Value::str(&b.name)),
                            ("href", b.href.as_deref().map_or(Value::Null, Value::str)),
                            ("n", Value::int(b.n as i128)),
                            (
                                "callers",
                                Value::List(
                                    b.callers
                                        .iter()
                                        .map(|(t, h)| Value::dict([("title", Value::str(t)), ("href", Value::str(h))]))
                                        .collect(),
                                ),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("new_href", v.new_href.as_deref().map_or(Value::Null, Value::str)),
    ])
}

fn md_chips(out: &mut String, label: &str, c: &[Chip]) {
    if c.is_empty() {
        return;
    }
    let line: Vec<String> = c
        .iter()
        .map(|c| {
            let name = match c.count {
                Some(n) => format!("{} {n}", c.label),
                None => c.label.clone(),
            };
            if c.here { format!("**{name}**") } else { format!("[{name}]({})", c.href) }
        })
        .collect();
    out.push_str(&format!("{label}: {}\n", line.join(" | ")));
}

pub fn to_md(v: &NoteList) -> String {
    let mut out = format!("## {} {}\n\n", words::NOTES_TITLE, v.total);
    md_chips(&mut out, words::NOTES_WHO, &v.who);
    md_chips(&mut out, words::NOTES_SORT, &v.sort);
    md_chips(&mut out, words::NOTES_TAGS, &v.tags);
    let f = &v.filter;
    let now: Vec<String> =
        [(words::NOTES_AREA, &f.area, &f.areas), (words::NOTES_PROJECT, &f.project, &f.projects), (words::NOTES_TYPE, &f.typ, &f.types)]
            .into_iter()
            .filter(|(_, on, _)| !on.is_empty())
            .map(|(k, on, groups)| {
                let name = groups.iter().flat_map(|g| g.opts.iter()).find(|(x, _)| x == on).map_or(on.as_str(), |(_, t)| t.as_str());
                format!("{k} {name}")
            })
            .chain((!f.from.is_empty() || !f.to.is_empty()).then(|| format!("{} {} - {}", words::NOTES_FROM, f.from, f.to)))
            .collect();
    if !now.is_empty() {
        out.push_str(&format!("{}: {}\n", words::NOTES_FILTER, now.join(" | ")));
    }
    out.push('\n');
    if v.rows.is_empty() {
        out.push_str(v.empty);
        out.push('\n');
    }
    for r in &v.rows {
        crate::doc::row_md(&mut out, r);
    }
    if let Some(h) = &v.more_href {
        out.push_str(&format!("\n[{}]({h})\n", words::more_link(v.more)));
    }
    if v.cap {
        out.push_str(&format!("\n{}\n", words::FIND_CAP));
    }
    if !v.today.is_empty() || !v.recent.is_empty() {
        out.push_str(&format!("\n### {}\n\n", words::NOTES_NEAR));
        for r in v.today.iter().chain(&v.recent) {
            crate::doc::row_md(&mut out, r);
        }
    }
    if !v.broken.is_empty() {
        out.push_str(&format!("\n### {} {}\n\n", words::NOTES_BROKEN, v.broken.len()));
        for b in &v.broken {
            let name = match &b.href {
                Some(h) => format!("[{}]({h})", b.name),
                None => b.name.clone(),
            };
            let callers: Vec<String> = b.callers.iter().map(|(t, h)| format!("[{t}]({h})")).collect();
            out.push_str(&format!("- {name} {} | {}\n", b.n, callers.join(" | ")));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask() -> Ask {
        Ask { n: STEP, ..Default::default() }
    }

    #[test]
    fn address_keeps_only_what_is_set() {
        assert_eq!(ask().href(), "/notes");
        let a = Ask { who: "bot", sort: Some("edited"), tags: vec!["여행".into(), "a b".into()], project: "0".into(), n: 100, ..ask() };
        assert_eq!(a.href(), "/notes?who=bot&sort=edited&tag=%EC%97%AC%ED%96%89&tag=a+b&project=0&n=100");
        assert_eq!(a.narrowing(), 3);
        assert!(!a.plain());
        assert_eq!(a.fresh().href(), "/notes?who=bot&sort=edited&tag=%EC%97%AC%ED%96%89&tag=a+b&project=0");
    }

    #[test]
    fn sort_chips_put_relevance_first_while_searching() {
        let codes = |a: &Ask| sort_chips(a).iter().map(|c| (c.code, c.here)).collect::<Vec<_>>();
        assert_eq!(codes(&ask()), [("made", true), ("edited", false), ("title", false), ("links", false)]);
        let a = Ask { q: "장".into(), ..ask() };
        assert_eq!(codes(&a), [("hit", true), ("made", false), ("edited", false), ("title", false), ("links", false)]);
        assert_eq!(sort_chips(&a)[1].href, "/notes?q=%EC%9E%A5&sort=made");
        assert_eq!(sort_chips(&ask())[0].href, "/notes");
    }

    #[test]
    fn tag_chips_put_kinds_first_and_keep_picked_tags() {
        let counts: Vec<(String, usize)> = [("일", 9), ("메모", 4), ("회고", 3), ("여행", 2)]
            .iter()
            .map(|(t, n)| ((*t).to_owned(), *n))
            .chain((0..20).map(|i| (format!("t{i:02}"), 20 - i)))
            .collect();
        let a = Ask { tags: vec!["없던".into()], ..ask() };
        let chips = tag_chips(&a, &counts);
        let names: Vec<&str> = chips.iter().map(|c| c.label.as_str()).collect();
        // 건 태그가 맨 앞, 갈래(메모), 많이 쓴 12개, 그 뒤 5번 넘게 쓴 것. 회고는 칩이 없다
        assert_eq!(names[..3], ["없던", "메모", "일"]);
        assert!(!names.contains(&"회고"));
        assert_eq!(names.len(), 1 + 1 + TOP_TAGS + 6);
        assert_eq!(chips[0].href, "/notes");
        assert!(chips[0].here && !chips[1].here);
        assert_eq!(chips[1].href, "/notes?tag=%EC%97%86%EB%8D%98&tag=%EB%A9%94%EB%AA%A8");
    }
}
