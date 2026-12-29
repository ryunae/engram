//! 프로젝트(`/projects`, `/projects/<번호>`). 옛 화면 「분류」(`/projects`)의 프로젝트, 거래처, 저장소 탭과 프로젝트 페이지
//! (`/project/N`)를 옮겼다(2026-12-29). 「분류」라는 말과 「영역」 탭은 없앴다: 영역은 별자리의 별이다.
//!
//! 목록: 위 칩(프로젝트, 거래처, 저장소), 만들기 칸, 검토할 프로젝트(14일 넘게 기록이 없는 진행 중 프로젝트, 묻는 카드),
//! 진행 중인 것을 큰 별마다 묶은 줄, 접은 「보류」와 「완료, 보관」. 원고와 자료집 틀, 인박스는 원고 화면과 인박스가 맡아 뺀다.
//! 프로젝트 화면: 머리(이름, 남은 일, 붙은 별 칩), 정보 칸(상태, 마감, 별칭, 저장소, 요약), 고치기와 작업일지 남기기,
//! 할 일과 일정, 노트, 작업일지, 언급된 글, 변경 기록. 넓은 화면(1200 이상)은 목록 | 내용 두 칸이다.
//!
//! 읽기는 옛 화면과 같은 API 다: `GET /projects?subkinds=project,client,repo&all=1&labels=1`(줄마다 별 이름표 `area_path`),
//! `GET /project?id=`(`core.project_page`), `GET /changes?id=`, `GET /stars`(별 이름과 고정 차례), `GET /types`(틀의 상태).
//! 쓰기는 `crate::project_write` 다. API, DB 함수, 마이그레이션은 바꾸지 않았다.

use engram_core::json::Value;
use jiff::Timestamp;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{
    Act, Block, Chip, Close, Doc, Group, Kind, Pair, Row, Section, StarGroup, Style, Tab, Toast, Tri, You, act_value, inline,
};
use crate::guard::Caller;
use crate::icons::Icon;
use crate::role;
use crate::views::now::{self, Ctx, Flash};
use crate::views::stars;
use crate::words;

pub const PATH: &str = "/projects";
pub const PREFIX: &str = "/projects/";
/// 검토할 프로젝트: 이만큼 기록이 없으면 묻는다(옛 화면과 같다).
pub const REVIEW_DAYS: i32 = 14;
/// 검토 카드는 오래된 것부터 이만큼만 보이고 나머지는 수로 알린다.
pub const REVIEW_TOP: usize = 3;
/// 이름 칸 한도(옛 화면 칸과 같다).
pub const NAME_MAX: usize = 200;
pub const SUMMARY_MAX: usize = 2000;
pub const REPOS_MAX: usize = 500;
/// 프로젝트 화면의 노트와 끝낸 일 수. 넘으면 「n개 더」다.
pub const NOTES_TOP: usize = 20;
pub const DONE_TOP: usize = 20;
pub const EVENTS_TOP: usize = 10;
pub const CHANGES_LIMIT: usize = 20;
/// 칸 「저장소」(owner/name 목록). 저장소 세션이 이 칸으로 프로젝트를 고른다.
pub const REPOS_KEY: &str = "저장소";
/// 틀이 없는 프로젝트의 상태(공통 단계).
pub const STAGES: [&str; 5] = ["계획중", "진행중", "완료", "보류", "보관"];
const LIST_Q: &str = "/projects?subkinds=project,client,repo&all=1&labels=1";
/// 별 이름표(`core.area_labels`)의 큰 별과 작은 별 사이. 화면에는 보이지 않는다(키보드 글자가 아니다).
const LABEL_SEP: &str = " \u{203a} ";

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match get(v, k) {
        Some(Value::Str(x)) => Some(x.as_str()),
        _ => None,
    }
}

fn int(v: &Value, k: &str) -> Option<String> {
    match get(v, k) {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

fn count(v: &Value, k: &str) -> usize {
    match get(v, k) {
        Some(Value::Int(n)) => n.parse().unwrap_or(0),
        _ => 0,
    }
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

pub fn digits(x: &str) -> bool {
    !x.is_empty() && x.len() <= 18 && x.bytes().all(|b| b.is_ascii_digit())
}

/// `/projects/7`, `/projects/7.md` 의 번호.
pub fn id_of(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(PREFIX)?;
    let id = rest.strip_suffix(".md").or_else(|| rest.strip_suffix(".json")).unwrap_or(rest);
    digits(id).then_some(id)
}

pub fn page_href(id: &str) -> String {
    format!("{PREFIX}{id}")
}

pub fn today_of(web: &Web) -> Date {
    web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date()
}

pub(crate) fn stamp_day(web: &Web, v: &Value, k: &str) -> Option<Date> {
    let t: Timestamp = s(v, k)?.parse().ok()?;
    Some(t.to_zoned_datetime(web.cfg.tz.clone()).date())
}

fn date_of(v: &Value, k: &str) -> Option<Date> {
    s(v, k)?.get(..10)?.parse().ok()
}

/// 단계가 살아 있는 것(목록 맨 위 묶음, 검토 카드).
pub fn live(stage: &str) -> bool {
    matches!(stage, "계획중" | "진행중")
}

// --- 종류 ---

/// 목록의 종류(칩). 사람과 장소는 따로 된 화면이다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sub {
    Project,
    Client,
    Repo,
}

impl Sub {
    pub const ALL: [Sub; 3] = [Sub::Project, Sub::Client, Sub::Repo];

    pub fn code(self) -> &'static str {
        match self {
            Sub::Project => "project",
            Sub::Client => "client",
            Sub::Repo => "repo",
        }
    }

    pub fn of(code: &str) -> Option<Sub> {
        Sub::ALL.into_iter().find(|x| x.code() == code)
    }

    pub fn word(self) -> &'static str {
        match self {
            Sub::Project => words::PJ_KIND_PROJECT,
            Sub::Client => words::PJ_KIND_CLIENT,
            Sub::Repo => words::PJ_KIND_REPO,
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            Sub::Project => words::PJ_NEW_PROJECT,
            Sub::Client => words::PJ_NEW_CLIENT,
            Sub::Repo => words::PJ_NEW_REPO,
        }
    }

    pub fn empty(self) -> &'static str {
        match self {
            Sub::Project => words::PJ_EMPTY_PROJECT,
            Sub::Client => words::PJ_EMPTY_CLIENT,
            Sub::Repo => words::PJ_EMPTY_REPO,
        }
    }

    /// 그 종류 목록 주소(돌아갈 곳).
    pub fn href(self) -> String {
        match self {
            Sub::Project => PATH.to_owned(),
            x => format!("{PATH}?kind={}", x.code()),
        }
    }
}

/// 쓰고 돌아갈 곳(목록 셋과 프로젝트 화면만). 모르는 값이면 목록이다.
pub fn back_of(b: Option<&str>) -> String {
    match b {
        Some(b) if Sub::ALL.iter().any(|x| x.href() == b) => b.to_owned(),
        Some(b) if id_of(b).is_some_and(|i| page_href(i) == b) => b.to_owned(),
        _ => PATH.to_owned(),
    }
}

// --- 별 자리 ---

/// 프로젝트가 붙은 별 하나(큰 별과 그 아래 작은 별, 이름).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub big: String,
    pub small: Option<String>,
}

impl Place {
    fn of(label: &str) -> Place {
        match label.split_once(LABEL_SEP) {
            Some((b, x)) => Place { big: b.to_owned(), small: Some(x.to_owned()) },
            None => Place { big: label.to_owned(), small: None },
        }
    }

    pub fn name(&self) -> &str {
        self.small.as_deref().unwrap_or(&self.big)
    }

    pub fn href(&self) -> String {
        match &self.small {
            Some(x) => stars::href(x, Some(&self.big)),
            None => stars::href(&self.big, None),
        }
    }
}

/// 별 이름표 글(`큰 › 작은, 다른 별`)을 자리들로 읽는다. 별 이름에 쉼표가 있을 수 있어 아는 이름표(`known`)를 먼저 맞춰 본다.
pub fn places(path: &str, known: &[String]) -> Vec<Place> {
    let mut out = Vec::new();
    let mut rest = path;
    while !rest.is_empty() {
        let hit = known
            .iter()
            .filter(|k| !k.is_empty() && rest.starts_with(k.as_str()) && (rest.len() == k.len() || rest[k.len()..].starts_with(", ")))
            .map(String::len)
            .max();
        let n = hit.unwrap_or_else(|| rest.find(", ").unwrap_or(rest.len()));
        let label = &rest[..n];
        if !label.is_empty() && !out.iter().any(|p: &Place| *p == Place::of(label)) {
            out.push(Place::of(label));
        }
        rest = rest[n..].strip_prefix(", ").unwrap_or(&rest[n..]);
    }
    out
}

/// 지도에서 읽은 별: 이름표(큰 › 작은), 고정한 큰 별(이름, 차례대로), 옮길 별 고르기.
#[derive(Clone, Debug, Default)]
pub struct Sky {
    pub labels: Vec<String>,
    pub pins: Vec<String>,
    pub targets: Vec<StarGroup>,
}

pub fn sky_of(map: &Value) -> Sky {
    let stars: Vec<(String, String, Option<String>)> =
        list(map, "stars").iter().filter_map(|x| Some((int(x, "id")?, s(x, "name")?.to_owned(), int(x, "parent_id")))).collect();
    let name = |id: &str| stars.iter().find(|x| x.0 == id).map(|x| x.1.clone());
    let labels = stars
        .iter()
        .map(|(_, n, p)| match p.as_deref().and_then(name) {
            Some(pn) => format!("{pn}{LABEL_SEP}{n}"),
            None => n.clone(),
        })
        .collect();
    let pins = list(map, "pins").iter().filter_map(|p| if let Value::Int(n) = p { name(n) } else { None }).collect();
    Sky { labels, pins, targets: stars::targets(map, None) }
}

// --- 목록 줄 ---

/// 목록 줄 하나(`core.project_lists`).
#[derive(Clone, Debug)]
pub struct Proj {
    pub id: String,
    pub name: String,
    pub sub: Sub,
    pub type_name: Option<String>,
    pub status: String,
    pub stage: String,
    pub due: Option<Date>,
    pub todo: usize,
    pub blocked: usize,
    pub done: usize,
    /// 사람이 마지막으로 남긴 기록의 날(봇 기록은 세지 않는다).
    pub last: Option<Date>,
    pub places: Vec<Place>,
}

/// 원고와 자료집 틀(원고 화면이 맡는다).
fn skipped_type(t: Option<&str>) -> bool {
    matches!(t, Some(t) if t == crate::views::ms::BOOK_TYPE || t == crate::ms_lib::SHELF_TYPE)
}

pub fn projs_of(web: &Web, data: &Value, sub: Sub, known: &[String]) -> Vec<Proj> {
    list(data, sub.code())
        .iter()
        .filter_map(|p| {
            let id = int(p, "id")?;
            let name = s(p, "name")?.to_owned();
            let type_name = s(p, "type").filter(|t| !t.is_empty()).map(str::to_owned);
            if name == engram_core::INBOX || skipped_type(type_name.as_deref()) {
                return None;
            }
            Some(Proj {
                id,
                name,
                sub,
                type_name,
                status: s(p, "status").unwrap_or("").to_owned(),
                stage: s(p, "stage").unwrap_or("").to_owned(),
                due: date_of(p, "due"),
                todo: count(p, "todo"),
                blocked: count(p, "blocked"),
                done: count(p, "done"),
                last: stamp_day(web, p, "last_at"),
                places: places(s(p, "area_path").unwrap_or(""), known),
            })
        })
        .collect()
}

/// 남은 일, 막힘, 마감(지났으면 지난 날 수). 막혔거나 마감이 지난 살아 있는 줄은 표시한다.
fn work_meta(p: &Proj, today: Date, r: &mut Row) {
    let open = p.todo + p.blocked;
    if open > 0 {
        r.meta.push(words::pj_open(open));
    }
    if p.blocked > 0 {
        r.meta.push(words::pj_blocked(p.blocked));
        r.flagged = live(&p.stage);
    }
    if let Some(d) = p.due {
        r.meta.push(words::pj_due(&words::date_short(d, today.year())));
        if d < today && live(&p.stage) {
            r.flagged = true;
            if let Ok(span) = today.since(d) {
                r.meta.push(words::overdue(span.get_days()));
            }
        }
    }
}

fn base_row(p: &Proj) -> Row {
    let mut r = Row::new(Kind::Project, p.name.clone());
    r.id = Some(p.id.clone());
    r.href = Some(page_href(&p.id));
    r
}

/// 진행 중 묶음의 줄: 작은 별(묶음 이름이 큰 별이다), 남은 일, 막힘, 마감.
pub fn live_row(p: &Proj, today: Date) -> Row {
    let mut r = base_row(p);
    if let Some(x) = p.places.first().and_then(|x| x.small.clone()) {
        r.meta.push(x);
    }
    work_meta(p, today, &mut r);
    r
}

/// 접은 묶음(보류, 완료, 보관)의 줄: 상태, 별, 다시 진행.
fn rest_row(p: &Proj, can: bool, back: &str) -> Row {
    let mut r = base_row(p);
    if p.stage != "보류" {
        r.meta.push(p.status.clone());
    }
    if let Some(x) = p.places.first() {
        r.meta.push(x.name().to_owned());
    }
    if can {
        r.acts = stage_act(&p.id, "resume", words::ACT_PJ_RESUME, false, back).into_iter().collect();
    }
    r
}

fn stage_act(id: &str, to: &'static str, label: &'static str, primary: bool, back: &str) -> Option<Act> {
    Act::new(find("project_stage"), &[id], primary)
        .map(|a| a.named(label).with("to", Some(to.to_owned())).with("back", Some(back.to_owned())))
}

/// 검토 카드: 계속(주 단추, 작업일지에 한 줄), 보류, 완료.
fn review_row(p: &Proj, today: Date, can: bool, back: &str) -> Row {
    let mut r = base_row(p);
    if let Some(x) = p.places.first() {
        r.meta.push(x.name().to_owned());
    }
    if let Some(l) = p.last
        && let Ok(span) = today.since(l)
    {
        r.meta.push(words::pj_quiet(span.get_days()));
    }
    if can {
        let keep = Act::new(find("project_keep"), &[&p.id], true).map(|a| crate::once::keyed(a.with("back", Some(back.to_owned()))));
        r.acts = keep
            .into_iter()
            .chain(stage_act(&p.id, "hold", words::ACT_PJ_HOLD, false, back))
            .chain(stage_act(&p.id, "finish", words::ACT_PJ_FINISH, false, back))
            .collect();
    }
    r
}

/// 기록이 없은 지 오래된 진행 중 프로젝트(오래된 것부터). 기록이 아예 없는 것은 묻지 않는다(옛 화면과 같다).
fn quiet(all: &[Proj], today: Date) -> Vec<&Proj> {
    let mut out: Vec<&Proj> = all
        .iter()
        .filter(|p| p.sub == Sub::Project && live(&p.stage))
        .filter(|p| p.last.is_some_and(|l| today.since(l).is_ok_and(|x| x.get_days() >= REVIEW_DAYS)))
        .collect();
    out.sort_by(|a, b| a.last.cmp(&b.last).then_with(|| a.name.cmp(&b.name)));
    out
}

/// 진행 중인 것을 큰 별마다 묶는다. 고정한 큰 별 차례, 그다음 이름 차례, 별 없는 것은 맨 뒤다.
pub fn grouped(rows: Vec<(Option<String>, Row)>, pins: &[String]) -> Vec<Group> {
    let mut bigs: Vec<String> = rows.iter().filter_map(|(b, _)| b.clone()).collect();
    bigs.sort();
    bigs.dedup();
    bigs.sort_by_key(|b| pins.iter().position(|p| p == b).unwrap_or(usize::MAX));
    let mut out: Vec<Group> = bigs
        .iter()
        .map(|b| Group {
            label: Some(b.clone()),
            rows: rows.iter().filter(|(x, _)| x.as_ref() == Some(b)).map(|(_, r)| r.clone()).collect(),
        })
        .collect();
    let none: Vec<Row> = rows.iter().filter(|(x, _)| x.is_none()).map(|(_, r)| r.clone()).collect();
    if !none.is_empty() {
        out.push(Group { label: Some(words::PJ_NO_STAR.to_owned()), rows: none });
    }
    out
}

/// 목록 화면 하나(한 종류).
#[derive(Clone, Debug)]
pub struct ListView {
    pub sub: Sub,
    /// 진행 중인 수(머리의 수).
    pub live: usize,
    pub chips: Vec<Chip>,
    pub new: Option<Act>,
    pub review: Vec<Row>,
    /// 보이지 않은 검토 카드 수.
    pub review_more: usize,
    pub groups: Vec<Group>,
    pub paused: Vec<Row>,
    pub ended: Vec<Row>,
}

impl ListView {
    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.review.iter().chain(self.groups.iter().flat_map(|g| g.rows.iter())).chain(self.paused.iter()).chain(self.ended.iter())
    }

    pub fn acts(&self) -> Vec<&Act> {
        self.new.iter().chain(self.rows().flat_map(|r| r.acts.iter())).collect()
    }

    /// 고른 줄을 표시한다(넓은 화면 왼쪽 목록).
    fn pick(&mut self, id: &str) {
        for g in &mut self.groups {
            for r in &mut g.rows {
                r.sel = r.id.as_deref() == Some(id);
            }
        }
        for r in self.paused.iter_mut().chain(self.ended.iter_mut()) {
            r.sel = r.id.as_deref() == Some(id);
        }
    }
}

pub fn chips(sub: Sub) -> Vec<Chip> {
    Sub::ALL.into_iter().map(|x| Chip { code: x.code(), label: x.word().to_owned(), count: None, href: x.href(), here: x == sub }).collect()
}

/// 한 종류의 목록. `can` 은 쓸 수 있는 사람(만들기와 줄의 단추).
pub fn list_view(all: &[Proj], sky: &Sky, sub: Sub, today: Date, can: bool) -> ListView {
    let back = sub.href();
    let mine: Vec<&Proj> = all.iter().filter(|p| p.sub == sub).collect();
    let live_rows: Vec<(Option<String>, Row)> =
        mine.iter().filter(|p| live(&p.stage)).map(|p| (p.places.first().map(|x| x.big.clone()), live_row(p, today))).collect();
    let quiet = quiet(all, today).into_iter().filter(|p| p.sub == sub).collect::<Vec<_>>();
    let new = can
        .then(|| Act::new(find("project_new"), &[], true))
        .flatten()
        .map(|a| crate::once::keyed(a.with("subkind", Some(sub.code().to_owned()))));
    ListView {
        sub,
        live: live_rows.len(),
        chips: chips(sub),
        new,
        review: quiet.iter().take(REVIEW_TOP).map(|p| review_row(p, today, can, &back)).collect(),
        review_more: quiet.len().saturating_sub(REVIEW_TOP),
        groups: grouped(live_rows, &sky.pins),
        paused: mine.iter().filter(|p| p.stage == "보류").map(|p| rest_row(p, can, &back)).collect(),
        ended: mine.iter().filter(|p| matches!(p.stage.as_str(), "완료" | "보관")).map(|p| rest_row(p, can, &back)).collect(),
    }
}

// --- 프로젝트 화면 ---

/// 고치기 양식. 이름, 상태(틀의 상태나 공통 단계), 마감, 별(붙은 별마다 하나와 더 붙일 빈 칸 하나), 저장소, 요약.
#[derive(Clone, Debug)]
pub struct EditForm {
    pub act: Act,
    pub name: String,
    pub status: String,
    pub statuses: Vec<String>,
    pub due: String,
    /// 붙은 별(바로 붙은 것만. 상위 프로젝트로 붙은 별은 여기서 바꾸지 않는다).
    pub stars: Vec<String>,
    pub targets: Vec<StarGroup>,
    pub repos: String,
    /// 요약 글. 한 쪽(8000자)보다 길면 여기서 고치지 않는다(없다).
    pub summary: Option<String>,
    pub cancel: String,
}

/// 프로젝트 화면 하나.
#[derive(Clone, Debug)]
pub struct PageView {
    pub id: String,
    pub name: String,
    pub sub: Option<Sub>,
    pub version: String,
    pub meta: Vec<String>,
    /// 붙은 별(이름, 별 판 주소).
    pub stars: Vec<(String, String)>,
    pub facts: Vec<(&'static str, String, Option<String>)>,
    pub edit_href: Option<String>,
    pub edit: Option<EditForm>,
    pub log_href: Option<String>,
    /// 작업일지 양식(연 때만).
    pub log: Option<Act>,
    pub old: Option<String>,
    pub tasks: Section,
    pub done: Vec<Row>,
    pub done_more: usize,
    pub events: Option<Section>,
    pub children: Option<Section>,
    pub notes: Section,
    pub logs: Section,
    pub said: Option<Section>,
    pub changes: Vec<Row>,
    pub changes_full: bool,
}

impl PageView {
    pub fn sections(&self) -> impl Iterator<Item = &Section> {
        [Some(&self.tasks), self.events.as_ref(), self.children.as_ref(), Some(&self.notes), Some(&self.logs), self.said.as_ref()]
            .into_iter()
            .flatten()
    }

    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.sections().flat_map(Section::rows).chain(self.done.iter()).chain(self.changes.iter())
    }

    pub fn acts(&self) -> Vec<&Act> {
        let mut out: Vec<&Act> = self.edit.iter().map(|e| &e.act).chain(self.log.iter()).collect();
        out.extend(self.rows().flat_map(|r| r.acts.iter()));
        out
    }

    /// 넓은 화면 오른쪽 칸(목록 화면에 고른 것). 고치기와 작업일지 양식은 열지 않는다.
    fn shown(mut self) -> PageView {
        self.edit = None;
        self.log = None;
        self
    }
}

pub(crate) fn section(role: &'static str, title: &'static str, note: Option<&'static str>, rows: Vec<Row>, empty: &'static str) -> Section {
    Section {
        role,
        title,
        note,
        style: Style::List,
        groups: vec![Group { label: None, rows }],
        empty,
        more: 0,
        next: None,
        more_href: None,
    }
}

/// 할 일 줄(지금 선과 같은 줄, 끝내기와 그만두기). 날이 있고 지나지 않았으면 그 날을 앞에 적는다. 동작 뒤에는 이 화면으로 온다.
pub(super) fn task_rows(c: &Ctx, page: &Value, back: &str) -> Vec<Row> {
    // 이 프로젝트 이름은 줄에 다시 적지 않는다
    let here = get(page, "project").and_then(|p| s(p, "name")).unwrap_or("").to_owned();
    ["blocked", "todo"]
        .iter()
        .flat_map(|k| list(page, k))
        .map(|t| {
            let mut r = now::task_row(c, t);
            r.meta.retain(|m| *m != here);
            if let Some(d) = date_of(t, "day").filter(|d| *d >= c.today) {
                r.meta.insert(0, stars::day_text(d, c.today));
            }
            r.acts = r.acts.into_iter().map(|a| a.with("back", Some(back.to_owned()))).collect();
            // 줄 전체를 누르면 그 할 일(별 판과 같다)
            r.href = r.id.as_ref().map(|i| format!("{}{i}", crate::views::item::PREFIX));
            r
        })
        .collect()
}

/// 끝낸 일 줄(새것부터). 줄을 누르면 그 할 일이다.
pub(crate) fn done_rows(page: &Value) -> Vec<Row> {
    list(page, "done")
        .iter()
        .rev()
        .map(|t| {
            let mut row = Row::new(Kind::TaskDone, s(t, "title").unwrap_or(""));
            row.id = int(t, "id");
            row.done = true;
            row.href = row.id.as_ref().map(|i| format!("{}{i}", crate::views::item::PREFIX));
            row
        })
        .collect()
}

pub(crate) fn item_row(web: &Web, x: &Value, kind: Kind, today: Date) -> Row {
    let mut r = Row::new(kind, s(x, "title").unwrap_or(""));
    r.id = int(x, "id");
    r.who = crate::views::proposal::who_of(web, s(x, "created_by"));
    if let Some(d) = stamp_day(web, x, "occurred_at") {
        r.meta.push(stars::day_text(d, today));
    }
    if let Some(t) = s(x, "type").filter(|t| !t.is_empty()) {
        r.meta.push(t.to_owned());
    }
    r.href = r.id.as_ref().map(|i| format!("{}{i}", crate::views::item::PREFIX));
    r
}

pub(crate) fn event_rows(x: &[Value], today: Date) -> Vec<Row> {
    let mut got: Vec<(Date, Row)> = x
        .iter()
        .filter_map(|e| {
            let d = date_of(e, "day")?;
            let last = date_of(e, "end_day").unwrap_or(d);
            (last >= today).then_some(())?;
            let mut r = Row::new(Kind::Event, s(e, "title").unwrap_or(""));
            r.id = int(e, "id");
            r.time = s(e, "starts_at").map(|t| t.get(..5).unwrap_or(t).to_owned());
            r.meta.push(stars::day_text(d, today));
            r.href = r.id.as_ref().map(|i| format!("{}{i}", crate::views::item::PREFIX));
            Some((d, r))
        })
        .collect();
    got.sort_by_key(|x| x.0);
    got.into_iter().take(EVENTS_TOP).map(|x| x.1).collect()
}

/// 본문에서 이 프로젝트를 언급한 글(`[[이름]]`, 들어오는 mention 연결). 지운 것은 뺀다.
pub(crate) fn said_rows(page: &Value) -> Vec<Row> {
    let links = get(page, "links").cloned().unwrap_or(Value::Null);
    list(&links, "in")
        .iter()
        .filter(|l| s(l, "kind") == Some("mention"))
        .filter_map(|l| {
            let it = get(l, "item")?;
            if s(it, "status") == Some("cancelled") {
                return None;
            }
            let kind = match s(it, "kind") {
                Some("task") => Kind::Task,
                Some("event") => Kind::Event,
                Some("log") => Kind::Log,
                _ => Kind::Note,
            };
            let mut r = Row::new(kind, s(it, "title").unwrap_or(""));
            r.id = int(it, "id");
            r.href = match (s(it, "kind"), &r.id) {
                (Some("project"), Some(i)) => Some(page_href(i)),
                (_, Some(i)) => Some(format!("{}{i}", crate::views::item::PREFIX)),
                _ => None,
            };
            Some(r)
        })
        .collect()
}

/// 변경 기록 줄: 무엇이 바뀌었는지(칸 이름), 언제, 누가.
/// `/changes?id=` 는 이 프로젝트에 든 할 일, 작업일지 같은 것의 바뀜도 함께 준다. 그런 줄은 그 항목 이름과 무엇을 했는지다.
pub(crate) fn change_rows(web: &Web, rows: &Value, here: &str, today: Date) -> Vec<Row> {
    let all: &[Value] = match rows {
        Value::List(l) => l,
        _ => &[],
    };
    all.iter()
        .map(|c| {
            let first = int(c, "version").as_deref() == Some("1");
            if let Some(other) = int(c, "item_id").filter(|i| i != here) {
                let mut r = Row::new(Kind::History, s(c, "title").unwrap_or(""));
                let what = match get(c, "changes").and_then(|x| s(x, "status")) {
                    _ if first => words::PJ_MADE,
                    Some("done") => words::PJ_TASK_DONE,
                    _ => words::PJ_FIXED,
                };
                let kind = match s(c, "kind") {
                    Some("task") => words::KIND_TASK,
                    Some("log") => words::KIND_LOG,
                    Some("note") => words::KIND_NOTE,
                    Some("event") => words::KIND_EVENT,
                    _ => "",
                };
                r.meta.push(if kind.is_empty() { what.to_owned() } else { format!("{kind} {what}") });
                if let Some(d) = stamp_day(web, c, "occurred_at") {
                    r.meta.push(stars::day_text(d, today));
                }
                r.who = crate::views::proposal::who_of(web, s(c, "actor"));
                r.href = Some(format!("{}{other}", crate::views::item::PREFIX));
                return r;
            }
            // 칸(props)은 그 안 이름(저장소, 소속 같은 한글 이름)으로 적는다
            let keys: Vec<&str> = match get(c, "changes") {
                Some(Value::Dict(m)) => m
                    .iter()
                    .flat_map(|(k, x)| match (k.as_str(), x) {
                        ("props", Value::Dict(p)) if !p.is_empty() => p.keys().map(String::as_str).collect::<Vec<_>>(),
                        _ => vec![words::pj_field(k)],
                    })
                    .filter(|w| !w.is_empty())
                    .collect(),
                _ => Vec::new(),
            };
            let mut seen: Vec<&str> = Vec::new();
            for k in keys {
                if !seen.contains(&k) {
                    seen.push(k);
                }
            }
            let title = if first || seen.is_empty() { words::PJ_MADE.to_owned() } else { seen.join(", ") };
            let mut r = Row::new(Kind::History, title);
            if let Some(d) = stamp_day(web, c, "occurred_at") {
                r.meta.push(stars::day_text(d, today));
            }
            r.who = crate::views::proposal::who_of(web, s(c, "actor"));
            r
        })
        .collect()
}

/// 저장소 칸(글이나 목록)을 `a/b, c/d` 로.
pub fn repos_text(props: &Value) -> String {
    match get(props, REPOS_KEY) {
        Some(Value::List(l)) => {
            l.iter().filter_map(|x| if let Value::Str(x) = x { Some(x.as_str()) } else { None }).collect::<Vec<_>>().join(", ")
        }
        Some(Value::Str(x)) => x.clone(),
        _ => String::new(),
    }
}

/// 틀의 상태 이름들(`GET /types`). 틀이 없거나 상태 목록이 없으면 공통 단계다.
pub fn statuses_of(type_name: Option<&str>, types: &Value) -> Vec<String> {
    let rows: &[Value] = match types {
        Value::List(l) => l,
        _ => list(types, "types"),
    };
    let found = type_name.and_then(|t| rows.iter().find(|x| s(x, "name") == Some(t)));
    let got: Vec<String> =
        found.map(|t| list(t, "statuses").iter().filter_map(|x| s(x, "value").map(str::to_owned)).collect()).unwrap_or_default();
    if got.is_empty() { STAGES.map(str::to_owned).to_vec() } else { got }
}

/// 틀의 상태 가운데 그 단계로 가는 첫 상태. 틀이 없거나 상태 목록이 없으면 단계 이름이 곧 상태다.
pub fn status_for(type_name: Option<&str>, types: &Value, stage: &str) -> Option<String> {
    let rows: &[Value] = match types {
        Value::List(l) => l,
        _ => list(types, "types"),
    };
    let found = type_name.and_then(|t| rows.iter().find(|x| s(x, "name") == Some(t)));
    let listed = found.map(|t| list(t, "statuses")).unwrap_or(&[]);
    if listed.is_empty() {
        return Some(stage.to_owned());
    }
    listed.iter().find(|x| s(x, "stage") == Some(stage)).and_then(|x| s(x, "value")).map(str::to_owned)
}

/// 붙은 별(바로 붙은 것, `link_id` 가 있는 것)의 번호와 연결 번호.
pub fn direct_stars(project: &Value) -> Vec<(String, String)> {
    list(project, "areas").iter().filter_map(|a| Some((int(a, "id")?, int(a, "link_id")?))).collect()
}

/// 화면에 쓰는 것.
pub struct Read<'a> {
    pub page: &'a Value,
    pub changes: Option<&'a Value>,
    /// 목록의 이 줄(마지막 기록 날).
    pub row: Option<&'a Proj>,
    /// 고치기 양식(연 때만): 옮길 별, 틀의 상태, 온 항목(요약 전체).
    pub edit: Option<(&'a Sky, &'a Value, &'a Value)>,
    pub log: bool,
}

pub fn page_view(web: &Web, r: &Read<'_>, you: &You) -> PageView {
    let c = Ctx::at(web);
    let today = c.today;
    let p = get(r.page, "project").cloned().unwrap_or(Value::Null);
    let id = int(&p, "id").unwrap_or_default();
    let here = page_href(&id);
    let name = s(&p, "name").unwrap_or("").to_owned();
    let sub = s(&p, "subkind").and_then(Sub::of);
    let version = int(&p, "version").unwrap_or_default();
    let can = you.can_write() && you.can(find("project_set"));
    let open = list(r.page, "todo").len() + list(r.page, "blocked").len();
    let done_n = list(r.page, "done").len();
    let mut meta = Vec::new();
    if open > 0 {
        meta.push(words::pj_open(open));
    }
    if done_n > 0 {
        meta.push(words::pj_done(done_n));
    }
    if let Some(l) = r.row.and_then(|x| x.last) {
        meta.push(words::pj_last(&stars::day_text(l, today)));
    }
    let stars: Vec<(String, String)> = list(&p, "areas")
        .iter()
        .filter_map(|a| {
            let n = s(a, "name")?;
            let parent = get(a, "parent").and_then(|x| s(x, "name"));
            Some((n.to_owned(), stars::href(n, parent)))
        })
        .collect();
    let status = s(&p, "status").unwrap_or("").to_owned();
    let mut facts: Vec<(&'static str, String, Option<String>)> = Vec::new();
    if !status.is_empty() {
        facts.push((words::PJ_STATUS, status.clone(), None));
    }
    let due = date_of(&p, "due");
    if let Some(d) = due {
        let left = d.since(today).map(|x| x.get_days()).unwrap_or(0);
        facts.push((words::PJ_DUE, words::pj_due_left(&words::date_short(d, today.year()), left), None));
    }
    let aliases: Vec<&str> =
        list(&p, "aliases").iter().filter_map(|a| if let Value::Str(a) = a { Some(a.as_str()) } else { None }).collect();
    if !aliases.is_empty() {
        facts.push((words::PJ_ALIASES, aliases.join(", "), None));
    }
    let props = get(&p, "props").cloned().unwrap_or(Value::Null);
    let repos = repos_text(&props);
    if !repos.is_empty() {
        facts.push((words::PJ_REPOS, repos.clone(), None));
    }
    if let Some(parent) = get(&p, "parent").filter(|x| s(x, "subkind") != Some("area"))
        && let (Some(pid), Some(pn)) = (int(parent, "id"), s(parent, "name"))
    {
        facts.push((words::PJ_PARENT, pn.to_owned(), Some(page_href(&pid))));
    }
    if let Some(t) = s(&p, "type").filter(|t| !t.is_empty()) {
        facts.push((words::PJ_TYPE, t.to_owned(), None));
    }
    let summary = s(&p, "summary").unwrap_or("").trim().to_owned();
    if !summary.is_empty() {
        let cut = matches!(get(&p, "summary_cut"), Some(Value::Bool(true)));
        facts.push((words::PJ_SUMMARY, if cut { format!("{summary}...") } else { summary }, None));
    }
    let edit = match (can, r.edit) {
        (true, Some((sky, types, item))) => Act::new(find("project_set"), &[&id], true).map(|act| {
            let full = s(item, "body").unwrap_or("").to_owned();
            let one_part = count(item, "body_parts") <= 1;
            EditForm {
                act: act.with("v", Some(version.clone())),
                name: name.clone(),
                status: status.clone(),
                statuses: {
                    let mut l = statuses_of(s(&p, "type").filter(|t| !t.is_empty()), types);
                    if !status.is_empty() && !l.contains(&status) {
                        l.insert(0, status.clone());
                    }
                    l
                },
                due: due.map(|d| d.to_string()).unwrap_or_default(),
                stars: direct_stars(&p).into_iter().map(|(a, _)| a).collect(),
                targets: sky.targets.clone(),
                repos: repos.clone(),
                summary: one_part.then_some(full),
                cancel: here.clone(),
            }
        }),
        _ => None,
    };
    let log = (can && r.log && edit.is_none()).then(|| Act::new(find("project_log"), &[&id], true)).flatten().map(crate::once::keyed);
    let tasks = section(role::PJ_TASKS, words::SEC_PJ_TASKS, None, task_rows(&c, r.page, &here), words::PJ_TASKS_EMPTY);
    let done_all = done_rows(r.page);
    let done_more = done_all.len().saturating_sub(DONE_TOP);
    let events = event_rows(list(r.page, "events"), today);
    let kids: Vec<Row> = list(&p, "children")
        .iter()
        .filter(|k| s(k, "subkind") != Some("area"))
        .filter_map(|k| {
            let mut row = Row::new(Kind::Project, s(k, "name")?);
            row.id = int(k, "id");
            row.href = row.id.as_ref().map(|i| page_href(i));
            if let Some(st) = s(k, "status") {
                row.meta.push(st.to_owned());
            }
            Some(row)
        })
        .collect();
    let notes_all: Vec<Row> = list(r.page, "notes").iter().map(|x| item_row(web, x, Kind::Note, today)).collect();
    let mut notes = section(
        role::PJ_NOTES,
        words::SEC_PJ_NOTES,
        Some(words::SEC_PJ_NEWEST),
        notes_all.iter().take(NOTES_TOP).cloned().collect(),
        words::PJ_EMPTY_ROWS,
    );
    notes.more = notes_all.len().saturating_sub(NOTES_TOP);
    if notes.more > 0 {
        notes.more_href = Some(format!("{}?who=all&project={id}", crate::note_list::PATH));
    }
    let logs: Vec<Row> = list(r.page, "journal").iter().map(|x| item_row(web, x, Kind::Log, today)).collect();
    let said = said_rows(r.page);
    let changes = r.changes.map(|c| change_rows(web, c, &id, today)).unwrap_or_default();
    PageView {
        name,
        sub,
        version,
        meta,
        stars,
        facts,
        edit_href: can.then(|| format!("{here}?edit=1")),
        edit,
        log_href: can.then(|| format!("{here}?log=1")),
        log,
        old: web.cfg.old_url.as_deref().map(|o| format!("{}/project/{id}", o.trim_end_matches('/'))),
        tasks,
        done: done_all.into_iter().take(DONE_TOP).collect(),
        done_more,
        events: (!events.is_empty()).then(|| section(role::PJ_EVENTS, words::SEC_PJ_EVENTS, None, events, words::PJ_EMPTY_ROWS)),
        children: (!kids.is_empty()).then(|| section(role::PJ_CHILDREN, words::SEC_PJ_CHILDREN, None, kids, words::PJ_EMPTY_ROWS)),
        notes,
        logs: section(role::PJ_LOGS, words::SEC_PJ_LOGS, Some(words::SEC_PJ_NEWEST), logs, words::PJ_EMPTY_ROWS),
        said: (!said.is_empty()).then(|| section(role::PJ_SAID, words::SEC_PJ_SAID, None, said, words::PJ_EMPTY_ROWS)),
        changes_full: changes.len() >= CHANGES_LIMIT,
        changes,
        id,
    }
}

// --- 알림 ---

/// 주소로 받는 알림 코드(해낸 것).
pub const DID_CODES: [&str; 7] =
    ["project_made", "project_saved", "project_logged", "project_kept", "project_held", "project_finished", "project_resumed"];
/// 주소로 받는 알림 코드(거절).
pub const SAY_CODES: &[&str] = &[
    "project_bad_name",
    "project_name_taken",
    "project_same",
    "project_bad_due",
    "project_bad_repos",
    "project_bad_star",
    "project_no_stage",
    "project_empty_log",
    "project_bad",
    "project_gone",
    "version_conflict",
    "not_found",
    "form_busy",
    "api_refused",
    "api_down",
    "api_timeout",
    "api_broken",
];

fn toast(did: Option<&str>, say: Option<&str>) -> Option<Toast> {
    if let Some(code) = say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::pj_say(code).to_owned(), warn: true, undo: None });
    }
    let code = did.and_then(|c| DID_CODES.iter().find(|x| **x == c))?;
    Some(Toast { code, text: words::pj_did(code).to_owned(), warn: false, undo: None })
}

// --- 읽기 ---

/// 주소의 물음.
#[derive(Default)]
pub struct Ask<'a> {
    pub kind: Option<&'a str>,
    pub edit: bool,
    pub log: bool,
    pub flash: Flash<'a>,
}

fn fail(e: &ApiFail) -> Doc {
    let (code, why) = e.status();
    Doc::fail(code, why, None)
}

/// 목록과 별(지도). 별을 못 읽어도 목록은 보인다(묶음 차례와 이름표 맞추기만 거칠어진다).
async fn read_all(web: &Web, b: Option<String>) -> Result<(Value, Sky), ApiFail> {
    let (got, map) = tokio::join!(web.api.get(b.clone(), LIST_Q.to_owned()), web.api.get(b, format!("/stars?day={}", today_of(web))));
    let sky = map.map(|m| sky_of(&m)).unwrap_or_default();
    Ok((got?, sky))
}

/// 목록 화면(`/projects`, `?kind=client|repo`). 넓은 화면은 오른쪽에 맨 위 진행 중인 것을 연다.
pub async fn list_page(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    let Some(sub) = Sub::of(ask.kind.unwrap_or("project")) else { return Doc::fail(404, "not_found", None) };
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let (data, sky) = match read_all(web, b.clone()).await {
        Ok(x) => x,
        Err(e) => return fail(&e),
    };
    let today = today_of(web);
    let can = you.can_write() && you.can(find("project_new"));
    let all = projs_of(web, &data, sub, &sky.labels);
    let mut view = list_view(&all, &sky, sub, today, can);
    let mut d = Doc::page(PATH, words::PJ_TITLE, Tab::Stars, you.clone());
    // 넓은 화면: 맨 위 진행 중인 것(없으면 접은 것의 첫 줄)
    let first =
        view.groups.iter().flat_map(|g| g.rows.iter()).chain(view.paused.iter()).chain(view.ended.iter()).find_map(|r| r.id.clone());
    let mut detail = Vec::new();
    if let Some(id) = first {
        let (page, changes) = tokio::join!(
            web.api.get(b.clone(), format!("/project?id={id}")),
            web.api.get(b.clone(), format!("/changes?id={id}&limit={CHANGES_LIMIT}"))
        );
        if let Ok(page) = page {
            let row = all.iter().find(|p| p.id == id);
            let v = page_view(web, &Read { page: &page, changes: changes.as_ref().ok(), row, edit: None, log: false }, &you).shown();
            view.pick(&id);
            detail.push(Block::Project(Box::new(v)));
        }
    }
    d.blocks.push(Block::Projects(Box::new(view)));
    d.tri = Some(Tri { line: Vec::new(), detail, label: words::DETAIL_PROJECT, close: None, wide_edit: false, pair: Some(Pair::Detail) });
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.toast = toast(ask.flash.did, ask.flash.say);
    d
}

/// 프로젝트 화면(`/projects/<번호>`). 별(영역)은 별 판으로, 사람과 장소는 사람 화면으로, 서랍은 옛 화면으로 넘긴다(`Err` 의 주소).
pub async fn project_page(web: &Web, who: &Caller, id: &str, ask: &Ask<'_>) -> Result<Doc, String> {
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let (page, changes, all) = tokio::join!(
        web.api.get(b.clone(), format!("/project?id={id}")),
        web.api.get(b.clone(), format!("/changes?id={id}&limit={CHANGES_LIMIT}")),
        read_all(web, b.clone())
    );
    let page = match page {
        Ok(p) => p,
        Err(ApiFail::Refused(404, _)) => return Ok(Doc::fail(404, "not_found", None)),
        Err(e) => return Ok(fail(&e)),
    };
    let p = get(&page, "project").cloned().unwrap_or(Value::Null);
    match s(&p, "subkind") {
        Some("area") => {
            // 아래 별이면 별 판 주소에 큰 별 이름이 든다(위 연결의 별)
            let up = get(&p, "parent").filter(|x| s(x, "subkind") == Some("area")).and_then(|x| s(x, "name"));
            return Err(stars::href(s(&p, "name").unwrap_or(""), up));
        }
        Some("person" | "place") => return Err(crate::views::people::page_href(id)),
        Some("drawer") => {
            return match web.cfg.old_url.as_deref() {
                Some(o) => Err(format!("{}/project/{id}", o.trim_end_matches('/'))),
                None => Ok(Doc::fail(404, "not_found", None)),
            };
        }
        _ => {}
    }
    let today = today_of(web);
    let (data, sky) = all.unwrap_or((Value::Null, Sky::default()));
    let sub = s(&p, "subkind").and_then(Sub::of).unwrap_or(Sub::Project);
    let projs = projs_of(web, &data, sub, &sky.labels);
    let can = you.can_write() && you.can(find("project_set"));
    // 고치기 양식은 틀의 상태와 요약 전체(API 의 화면 읽기는 요약을 300자에서 자른다)를 더 읽는다
    let typed = s(&p, "type").filter(|t| !t.is_empty()).is_some();
    let (types, item) = if ask.edit && can {
        let types = async { if typed { web.api.get(b.clone(), "/types".to_owned()).await.unwrap_or(Value::Null) } else { Value::Null } };
        let (t, i) = tokio::join!(types, web.api.get(b.clone(), format!("/item?id={id}")));
        (t, i.unwrap_or(Value::Null))
    } else {
        (Value::Null, Value::Null)
    };
    let row = projs.iter().find(|x| x.id == id);
    let read =
        Read { page: &page, changes: changes.as_ref().ok(), row, edit: (ask.edit && can).then_some((&sky, &types, &item)), log: ask.log };
    let view = page_view(web, &read, &you);
    let title = format!("{} | {}", view.name, words::PJ_TITLE);
    let mut d = Doc::page(page_href(id), title, Tab::Stars, you);
    let mut left = list_view(&projs, &sky, sub, today, can);
    left.pick(id);
    d.blocks.push(Block::Project(Box::new(view)));
    d.tri = Some(Tri {
        line: vec![Block::Projects(Box::new(left))],
        detail: Vec::new(),
        label: words::DETAIL_PROJECT,
        close: Some(Close { href: sub.href(), label: words::DETAIL_LIST, icon: Icon::Folder }),
        wide_edit: false,
        pair: Some(Pair::Detail),
    });
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.capture_project = Some(id.to_owned());
    d.toast = toast(ask.flash.did, ask.flash.say).or_else(|| now::toast_at(&d, &ask.flash, Some(&page_href(id))));
    Ok(d)
}

// --- 별 판의 프로젝트 구역 ---

/// 별 판(`/about/<별>`)의 「프로젝트」 구역 줄. 그 별에 붙은 진행 중인 프로젝트, 거래처, 저장소다(큰 별은 아래 별 것도).
/// `parent` 는 이 별이 아래 별이면 그 큰 별 이름이다.
/// `own` 이면 큰 별에 바로 붙은 것만(아래 별 밖, 노트 거르기와 같다).
pub fn star_rows(web: &Web, data: &Value, name: &str, parent: Option<&str>, kids: &[String], own: bool) -> Vec<Row> {
    let today = today_of(web);
    let mut known: Vec<String> = match parent {
        Some(p) => vec![format!("{p}{LABEL_SEP}{name}")],
        None => std::iter::once(name.to_owned()).chain(kids.iter().map(|k| format!("{name}{LABEL_SEP}{k}"))).collect(),
    };
    known.sort();
    let hit = |x: &Place| match parent {
        Some(p) => x.big == p && x.small.as_deref() == Some(name),
        None => x.big == name && !(own && x.small.is_some()),
    };
    Sub::ALL
        .into_iter()
        .flat_map(|sub| projs_of(web, data, sub, &known))
        .filter(|p| live(&p.stage) && p.places.iter().any(&hit))
        .map(|p| {
            let mut r = base_row(&p);
            if p.sub != Sub::Project {
                r.meta.push(p.sub.word().to_owned());
            }
            if parent.is_none()
                && let Some(x) = p.places.iter().find(|x| hit(x)).and_then(|x| x.small.clone())
            {
                r.meta.push(x);
            }
            work_meta(&p, today, &mut r);
            r
        })
        .collect()
}

/// 별 판이 읽는 목록 주소.
pub fn star_query() -> &'static str {
    LIST_Q
}

// --- .json, .md ---

fn opt_act(a: Option<&Act>) -> Value {
    a.map_or(Value::Null, act_value)
}

fn rows_json(rows: &[Row]) -> Value {
    Value::List(rows.iter().map(crate::doc::row_json).collect())
}

pub fn list_json(v: &ListView) -> Value {
    Value::dict([
        ("role", Value::str(role::PROJECTS)),
        ("kind", Value::str(v.sub.code())),
        ("live", Value::int(v.live as i128)),
        (
            "chips",
            Value::List(
                v.chips
                    .iter()
                    .map(|c| {
                        Value::dict([
                            ("code", Value::str(c.code)),
                            ("label", Value::str(&c.label)),
                            ("href", Value::str(&c.href)),
                            ("here", Value::Bool(c.here)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("new", opt_act(v.new.as_ref())),
        ("review", rows_json(&v.review)),
        ("review_more", Value::int(v.review_more as i128)),
        (
            "groups",
            Value::List(
                v.groups
                    .iter()
                    .map(|g| Value::dict([("label", g.label.as_deref().map_or(Value::Null, Value::str)), ("rows", rows_json(&g.rows))]))
                    .collect(),
            ),
        ),
        ("paused", rows_json(&v.paused)),
        ("ended", rows_json(&v.ended)),
    ])
}

pub fn list_md(v: &ListView) -> String {
    let mut out = format!("## {} ({})\n\n", v.sub.word(), v.live);
    out.push_str(&v.chips.iter().map(|c| format!("[{}]({})", c.label, c.href)).collect::<Vec<_>>().join(" | "));
    out.push_str("\n\n");
    if !v.review.is_empty() {
        out.push_str(&format!("### {}\n\n", words::PJ_REVIEW));
        for r in &v.review {
            crate::doc::row_md(&mut out, r);
        }
        if v.review_more > 0 {
            out.push_str(&format!("{}\n", words::more(v.review_more)));
        }
        out.push('\n');
    }
    if v.groups.is_empty() {
        out.push_str(&format!("{}\n\n", v.sub.empty()));
    }
    for g in &v.groups {
        out.push_str(&format!("### {}\n\n", g.label.as_deref().unwrap_or(words::PJ_NO_STAR)));
        for r in &g.rows {
            crate::doc::row_md(&mut out, r);
        }
        out.push('\n');
    }
    for (title, rows) in [(words::PJ_PAUSED, &v.paused), (words::PJ_ENDED, &v.ended)] {
        if !rows.is_empty() {
            out.push_str(&format!("### {title}\n\n"));
            for r in rows {
                crate::doc::row_md(&mut out, r);
            }
            out.push('\n');
        }
    }
    if v.new.is_some() {
        out.push_str(&format!("{}: POST {PATH} (subkind={}, name)\n", words::ACT_PJ_NEW, v.sub.code()));
    }
    out
}

pub fn page_json(v: &PageView) -> Value {
    let edit = v.edit.as_ref().map_or(Value::Null, |e| {
        Value::dict([
            ("action", act_value(&e.act)),
            ("name", Value::str(&e.name)),
            ("status", Value::str(&e.status)),
            ("statuses", Value::List(e.statuses.iter().map(Value::str).collect())),
            ("due", Value::str(&e.due)),
            ("stars", Value::List(e.stars.iter().map(Value::str).collect())),
            ("repos", Value::str(&e.repos)),
            ("summary", e.summary.as_deref().map_or(Value::Null, Value::str)),
        ])
    });
    Value::dict([
        ("role", Value::str(role::PROJECT)),
        ("id", Value::str(&v.id)),
        ("name", Value::str(&v.name)),
        ("kind", v.sub.map_or(Value::Null, |x| Value::str(x.code()))),
        ("version", Value::str(&v.version)),
        ("meta", Value::List(v.meta.iter().map(Value::str).collect())),
        ("stars", Value::List(v.stars.iter().map(|(n, h)| Value::dict([("name", Value::str(n)), ("href", Value::str(h))])).collect())),
        (
            "facts",
            Value::List(
                v.facts
                    .iter()
                    .map(|(k, x, h)| {
                        Value::dict([
                            ("label", Value::str(*k)),
                            ("value", Value::str(x)),
                            ("href", h.as_deref().map_or(Value::Null, Value::str)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("edit", edit),
        ("log", opt_act(v.log.as_ref())),
        ("old", v.old.as_deref().map_or(Value::Null, Value::str)),
        ("sections", Value::List(v.sections().map(crate::doc::section_json).collect())),
        ("done", rows_json(&v.done)),
        ("done_more", Value::int(v.done_more as i128)),
        ("changes", rows_json(&v.changes)),
    ])
}

/// 쪽 머리(`# 이름 / 프로젝트`) 아래에 붙는다.
pub fn page_md(v: &PageView) -> String {
    let mut out = String::new();
    if !v.meta.is_empty() {
        out.push_str(&format!("{}\n\n", v.meta.join(" | ")));
    }
    if !v.stars.is_empty() {
        out.push_str(&format!(
            "{}: {}\n\n",
            words::PJ_STAR,
            v.stars.iter().map(|(n, h)| format!("[{}]({h})", inline(n))).collect::<Vec<_>>().join(", ")
        ));
    }
    for (k, x, h) in &v.facts {
        match h {
            Some(h) => out.push_str(&format!("- {k}: [{}]({h})\n", inline(x))),
            None => out.push_str(&format!("- {k}: {}\n", inline(x))),
        }
    }
    if !v.facts.is_empty() {
        out.push('\n');
    }
    for sec in v.sections() {
        crate::doc::section_md(&mut out, sec);
        if sec.role == role::PJ_TASKS && !v.done.is_empty() {
            out.push_str(&format!("### {}\n\n", words::PJ_DONE_FOLD));
            for r in &v.done {
                crate::doc::row_md(&mut out, r);
            }
            out.push('\n');
        }
    }
    if !v.changes.is_empty() {
        out.push_str(&format!("## {}\n\n", words::PJ_CHANGES));
        for r in &v.changes {
            crate::doc::row_md(&mut out, r);
        }
        out.push('\n');
    }
    if v.edit_href.is_some() {
        out.push_str(&format!("{}: POST {PREFIX}{} (v, name, status, due, star, repos, summary)\n", words::ACT_PJ_SET, v.id));
        out.push_str(&format!("{}: POST {PREFIX}{}/log (text)\n\n", words::PJ_LOG_OPEN, v.id));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_split_on_known_names_first() {
        let known = vec![format!("일{LABEL_SEP}가, 나"), "둘".to_owned()];
        let got = places(&format!("일{LABEL_SEP}가, 나, 둘, 셋{LABEL_SEP}넷"), &known);
        assert_eq!(
            got,
            [
                Place { big: "일".into(), small: Some("가, 나".into()) },
                Place { big: "둘".into(), small: None },
                Place { big: "셋".into(), small: Some("넷".into()) },
            ]
        );
        assert!(places("", &known).is_empty());
        assert_eq!(places("외로운", &[]), [Place { big: "외로운".into(), small: None }]);
    }

    #[test]
    fn ids_and_backs() {
        assert_eq!(id_of("/projects/7"), Some("7"));
        assert_eq!(id_of("/projects/7.json"), Some("7"));
        assert_eq!(id_of("/projects/x"), None);
        assert_eq!(back_of(Some("/projects?kind=repo")), "/projects?kind=repo");
        assert_eq!(back_of(Some("/projects/12")), "/projects/12");
        assert_eq!(back_of(Some("/projects/12?edit=1")), "/projects");
        assert_eq!(back_of(Some("https://x.example/")), "/projects");
    }

    #[test]
    fn statuses_follow_the_type() {
        let types = engram_core::json::loads(
            r#"[{"name": "출판", "statuses": [{"value": "기획", "stage": "계획중"}, {"value": "집필", "stage": "진행중"}, {"value": "출간", "stage": "완료"}]}]"#,
        )
        .unwrap();
        assert_eq!(statuses_of(Some("출판"), &types), ["기획", "집필", "출간"]);
        assert_eq!(statuses_of(None, &types), STAGES);
        assert_eq!(status_for(Some("출판"), &types, "완료").as_deref(), Some("출간"));
        assert_eq!(status_for(Some("출판"), &types, "보류"), None);
        assert_eq!(status_for(None, &types, "보류").as_deref(), Some("보류"));
    }

    #[test]
    fn groups_follow_pins_then_names() {
        let row = |t: &str| Row::new(Kind::Project, t);
        let rows = vec![
            (Some("하".to_owned()), row("a")),
            (None, row("b")),
            (Some("가".to_owned()), row("c")),
            (Some("고정".to_owned()), row("d")),
        ];
        let g = grouped(rows, &["고정".to_owned()]);
        let labels: Vec<&str> = g.iter().map(|g| g.label.as_deref().unwrap_or("")).collect();
        assert_eq!(labels, ["고정", "가", "하", "별 없음"]);
    }
}
