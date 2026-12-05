//! 읽은 패키지를 Engram 에 만들 글 목록으로 바꾼다. 여기서는 아무것도 부르지 않는다(SPEC 3.7 의 표).
//!
//! 원고는 틀 「원고」의 프로젝트, 바인더 항목은 틀 「원고 글」의 노트다. 스크리브너의 폴더는 모두 장, 초고 아래 글은 장면이다.
//! 초고 밖의 「인물」「장소」 폴더 아래 글은 인물·장소 시트다. 휴지통과 글이 아닌 자료는 넣지 않고 센다.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::pack::{Item, Kind, Project};
use crate::rtf::Lost;

/// 화면(`/write`)이 받는 본문 길이. 넘는 글은 CLI 로만 고친다.
const SCREEN_MAX: usize = 40_000;
const NO_TITLE: &str = "제목 없음";
/// 틀 「원고 글」에 처음부터 있는 칸. 사용자 칸 이름이 이것과 같으면 다른 이름으로 담는다.
pub const BUILT_IN: [&str; 10] =
    ["role", "synopsis", "label", "scene_status", "include", "notes", "target_words", "pov", "place", "story_date"];
const CHARACTERS: [&str; 6] = ["characters", "character", "cast", "인물", "등장인물", "캐릭터"];
const PLACES: [&str; 6] = ["places", "place", "locations", "settings", "장소", "배경"];
const POV: [&str; 5] = ["pov", "pointofview", "viewpoint", "시점", "화자"];
const PLACE: [&str; 5] = ["place", "location", "setting", "장소", "배경"];
const DATE: [&str; 5] = ["date", "storydate", "날짜", "이야기날짜", "일시"];

#[derive(Clone, Debug, Default)]
pub struct Opts {
    /// 원고 이름. 없으면 패키지 이름.
    pub title: Option<String>,
    /// 인물 시트 폴더로 볼 제목(기본 이름에 더한다).
    pub characters: Vec<String>,
    pub places: Vec<String>,
}

/// 만들 글 하나.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// 패키지 안의 id. 다시 보내도 글이 두 벌이 되지 않게 `source_key` 에 쓴다.
    pub key: String,
    /// `entries` 안의 자리. 없으면 원고 바로 아래다.
    pub parent: Option<usize>,
    pub title: String,
    pub role: &'static str,
    pub body: String,
    pub tags: Vec<String>,
    /// `role` 을 뺀 칸.
    pub props: Map<String, Value>,
    /// 쓰기 문이 받지 않아 비워 둘 칸과 걸린 규칙. `engram::check` 가 채운다.
    pub withheld: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub title: String,
    /// 패키지의 식별자.
    pub source: String,
    pub format: u8,
    pub draft_target: Option<u64>,
    pub entries: Vec<Entry>,
    /// 글에 쓰인 라벨과 색. 틀의 선택지에 없으면 더한다. 선택지는 뺄 수 없어서 쓰이지 않은 라벨은 더하지 않는다.
    pub labels: Vec<(String, Option<String>)>,
    pub statuses: Vec<String>,
    /// 틀에 있어야 하는 사용자 칸.
    pub fields: Vec<String>,
    /// 컬렉션이 있어 역할 선택지 `collection` 이 필요하다.
    pub collection_role: bool,
    /// (어느 글에서, 어느 글로, 연결 종류)
    pub links: Vec<(usize, usize, &'static str)>,
    /// (그릇, 글, x, y). 그릇이 없으면 원고다.
    pub spots: Vec<(Option<usize>, usize, f64, f64)>,
    /// 넣지 않는 것.
    pub skipped: Vec<String>,
    /// 알아 둘 것.
    pub notes: Vec<String>,
    /// 적용을 막는 것. 하나라도 있으면 적용하지 않는다.
    pub blockers: Vec<String>,
}

/// 견줄 때 쓰는 이름. 글자와 숫자만 소문자로.
fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// `2024-12-21…` 의 앞 날짜. 달력에 없는 날은 받지 않는다(API 가 그 글을 통째로 거절한다).
fn day(v: &str) -> Option<String> {
    let d = v.get(..10).filter(|d| d.is_ascii())?;
    let n: Vec<u32> = d.split('-').filter_map(|p| p.parse().ok()).collect();
    let &[y, m, dd] = n.as_slice() else { return None };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = match m {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (d.len() == 10 && d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-' && y >= 1 && (1..=last).contains(&dd)).then(|| d.to_owned())
}

fn count(it: &Item) -> usize {
    1 + it.children.iter().map(count).sum::<usize>()
}

fn any_include(it: &Item) -> bool {
    it.include.is_some() || it.children.iter().any(any_include)
}

#[derive(Default)]
struct Builder {
    plan: Plan,
    opts: Opts,
    /// 패키지 id → entries 자리
    at: HashMap<String, usize>,
    /// 패키지에 컴파일 포함 표시가 하나라도 있다. 있으면 표시 없는 글은 제외다.
    marks: bool,
    lost: Lost,
    /// (장면 자리, 인물 이름 칸의 값)
    cast: Vec<(usize, String)>,
    trash: usize,
    other: usize,
    images: usize,
    char_targets: usize,
    bad_dates: usize,
    long: usize,
    kept_in: usize,
    raw_spots: Vec<(Option<usize>, String, f64, f64)>,
}

impl Builder {
    fn sheet(&self, title: &str) -> Option<&'static str> {
        let t = norm(title);
        let has = |base: &[&str], more: &[String]| base.contains(&t.as_str()) || more.iter().any(|m| norm(m) == t);
        if has(&CHARACTERS, &self.opts.characters) {
            Some("character")
        } else if has(&PLACES, &self.opts.places) {
            Some("place")
        } else {
            None
        }
    }

    fn field(&mut self, title: &str) -> String {
        let name = if BUILT_IN.contains(&title) { format!("{title} (스크리브너)") } else { title.to_owned() };
        if !self.plan.fields.contains(&name) {
            self.plan.fields.push(name.clone());
        }
        name
    }

    fn add(&mut self, it: &Item, parent: Option<usize>, in_draft: bool, sheet: Option<&'static str>) {
        match it.kind {
            Kind::Trash => return self.trash += count(it) - 1,
            Kind::Other(_) => return self.other += count(it),
            _ => {}
        }
        let in_draft = in_draft || it.kind == Kind::Draft;
        let holder = matches!(it.kind, Kind::Draft | Kind::Research | Kind::Folder);
        let role = match (holder, in_draft, sheet) {
            (true, _, _) => "chapter",
            (false, false, Some(s)) => s,
            _ => "scene",
        };
        let inner = if holder && !in_draft { self.sheet(&it.title).or(sheet) } else { sheet };
        let mut props = Map::new();
        let mut put = |k: &str, v: Value| props.insert(k.to_owned(), v);
        if !it.synopsis.is_empty() {
            put("synopsis", json!(it.synopsis));
        }
        if !it.notes.is_empty() {
            put("notes", json!(it.notes));
        }
        if let Some(l) = &it.label {
            put("label", json!(l));
            if !self.plan.labels.iter().any(|(n, _)| n == l) {
                self.plan.labels.push((l.clone(), None));
            }
        }
        if let Some(s) = &it.status {
            put("scene_status", json!(s));
            if !self.plan.statuses.contains(s) {
                self.plan.statuses.push(s.clone());
            }
        }
        // 초고 밖은 컴파일에 들지 않는다. 초고 안은 패키지의 표시를 따른다.
        // Engram 은 그릇을 빼면 아래 글도 빠지므로, 아래 글이 있는 글은 표시가 없어도 빼지 않는다
        let include = match (in_draft, it.include, self.marks) {
            (false, _, _) => Some("제외"),
            (true, Some(true), _) => Some("포함"),
            (true, _, true) if it.kind != Kind::Draft && it.children.is_empty() => Some("제외"),
            (true, _, true) if it.kind != Kind::Draft => {
                self.kept_in += usize::from(!it.body.is_empty());
                None
            }
            _ => None,
        };
        if let Some(v) = include {
            put("include", json!(v));
        }
        match it.target {
            Some(t) if t.words => drop(put("target_words", json!(t.n))),
            Some(_) => self.char_targets += 1,
            None => {}
        }
        let mut cast = None;
        for (title, value) in &it.custom {
            let key = norm(title);
            let known = if POV.contains(&key.as_str()) {
                Some(("pov", value.clone()))
            } else if PLACE.contains(&key.as_str()) {
                Some(("place", value.clone()))
            } else if DATE.contains(&key.as_str()) {
                let d = day(value);
                self.bad_dates += usize::from(d.is_none());
                d.map(|d| ("story_date", d))
            } else {
                None
            };
            match known {
                Some((k, v)) if !props.contains_key(k) => drop(props.insert(k.to_owned(), json!(v))),
                _ => {
                    if CHARACTERS.contains(&key.as_str()) {
                        cast = Some(value.clone());
                    }
                    let name = self.field(title);
                    props.insert(name, json!(value));
                }
            }
        }
        self.long += usize::from(it.body.chars().count() > SCREEN_MAX);
        self.images += usize::from(it.image);
        it.lost.iter().for_each(|(k, v)| *self.lost.entry(k).or_default() += v);
        let me = self.plan.entries.len();
        self.at.insert(it.id.clone(), me);
        self.cast.extend(cast.map(|c| (me, c)));
        self.raw_spots.extend(it.spots.iter().map(|(id, x, y)| (Some(me), id.clone(), *x, *y)));
        let title = if it.title.trim().is_empty() { NO_TITLE.to_owned() } else { it.title.trim().to_owned() };
        self.plan.entries.push(Entry {
            key: it.id.clone(),
            parent,
            title,
            role,
            body: it.body.clone(),
            tags: it.keywords.clone(),
            props,
            withheld: Vec::new(),
        });
        for c in &it.children {
            self.add(c, Some(me), in_draft, inner);
        }
    }
}

pub fn plan(p: &Project, opts: &Opts) -> Plan {
    let mut b = Builder { opts: opts.clone(), marks: p.roots.iter().any(any_include), ..Builder::default() };
    b.plan.title = opts.title.clone().unwrap_or_else(|| p.name.clone());
    (b.plan.source, b.plan.format) = (p.id.clone(), p.format);
    match p.draft_target {
        Some(t) if t.words => b.plan.draft_target = Some(t.n),
        Some(_) => b.char_targets += 1,
        None => {}
    }
    for it in &p.roots {
        b.add(it, None, false, None);
    }
    for (name, color) in &mut b.plan.labels {
        *color = p.colors.get(name).cloned();
    }
    // 인물·장소 시트와의 연결: 이름이 시트 제목과 똑같을 때만 잇는다
    let sheet = |plan: &Plan, role: &str, name: &str| plan.entries.iter().position(|e| e.role == role && e.title == name.trim());
    for (from, names) in std::mem::take(&mut b.cast) {
        for name in names.split([',', ';', '/', '\n']) {
            b.plan.links.extend(sheet(&b.plan, "character", name).map(|to| (from, to, "cast")));
        }
    }
    for from in 0..b.plan.entries.len() {
        let place = b.plan.entries[from].props.get("place").and_then(Value::as_str).map(str::to_owned);
        b.plan.links.extend(place.and_then(|name| sheet(&b.plan, "place", &name)).map(|to| (from, to, "setting")));
    }
    // 자유 배치 자리는 그 그릇 바로 아래 글의 것만 둔다
    let mut stray = 0;
    for (holder, id, x, y) in std::mem::take(&mut b.raw_spots) {
        match b.at.get(&id) {
            Some(&child) if b.plan.entries[child].parent == holder => b.plan.spots.push((holder, child, x, y)),
            _ => stray += 1,
        }
    }
    // 손으로 모은 컬렉션은 역할 collection 인 글 하나와 참조 연결이다. 저장된 검색은 넣지 않는다
    let (lists, searches): (Vec<_>, Vec<_>) = p.collections.iter().partition(|c| !c.search);
    let lists: Vec<_> = lists.into_iter().filter(|c| c.items.iter().any(|id| b.at.contains_key(id))).collect();
    if !lists.is_empty() {
        b.plan.collection_role = true;
        let shelf = b.plan.entries.len();
        let out = || Map::from_iter([("include".to_owned(), json!("제외"))]);
        b.plan.entries.push(Entry {
            key: "collections".to_owned(),
            title: "컬렉션".to_owned(),
            role: "chapter",
            props: out(),
            ..Entry::default()
        });
        for c in lists {
            let me = b.plan.entries.len();
            let title = if c.title.trim().is_empty() { NO_TITLE.to_owned() } else { c.title.trim().to_owned() };
            b.plan.entries.push(Entry {
                key: format!("collection:{title}"),
                parent: Some(shelf),
                title,
                role: "collection",
                props: out(),
                ..Entry::default()
            });
            b.plan.links.extend(c.items.iter().filter_map(|id| b.at.get(id)).map(|&to| (me, to, "bookmark")));
        }
    }
    let mut plan = std::mem::take(&mut b.plan);
    let skipped = [
        (b.trash, "휴지통의 글"),
        (b.other, "글이 아닌 자료(PDF·그림 등)"),
        (p.snapshots, "스크리브너 스냅샷"),
        (b.images, "줄거리 이미지로 보이는 그림"),
        (searches.len(), "저장된 검색 컬렉션"),
        (b.char_targets, "글자 수 목표(Engram 의 목표는 단어 수)"),
        (stray, "그릇 바로 아래 글이 아닌 자유 배치 자리"),
    ];
    plan.skipped.extend(skipped.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{what} {n}개")));
    if plan.entries.iter().any(|e| !e.body.is_empty()) {
        let gone: Vec<String> = b.lost.iter().map(|(k, v)| format!("{k} {v}")).collect();
        let tail = if gone.is_empty() { String::new() } else { format!(" 빠진 것: {}", gone.join(" · ")) };
        plan.notes.push(format!("본문과 노트는 마크다운으로 바꿔요. 서식은 굵게와 기울임만 남고 글꼴·크기·색·들여쓰기는 빠져요.{tail}"));
    }
    let notes = [
        (b.bad_dates, "날짜 칸의 값 {n}개는 날짜(YYYY-MM-DD)로 읽지 못해 이야기 날짜가 아니라 그 이름의 글 칸에 담아요"),
        (b.long, "4만 자를 넘는 글 {n}개는 화면(/write)에서 고치지 못하고 CLI 로만 고쳐요"),
        (b.kept_in, "컴파일 포함 표시가 없지만 아래 글이 있는 글 {n}개는 빼지 않았어요(Engram 은 그릇을 빼면 아래 글도 빠져요)"),
        (usize::from(!b.marks && !plan.entries.is_empty()), "패키지에 컴파일 포함 표시가 하나도 없어 초고 아래 글을 모두 포함으로 둬요"),
    ];
    plan.notes.extend(notes.iter().filter(|(n, _)| *n > 0).map(|(n, text)| text.replace("{n}", &n.to_string())));
    plan
}
