//! 사람과 장소(`/people`, `/people/<번호>`). 옛 화면 「사람과 장소」(`/people`, 분류의 사람·장소 탭)와 사람·장소 페이지
//! (`/project/N`)를 옮겼다(2026-12-29). 사람과 장소는 일이 사는 곳(프로젝트)이 아니라 할 일, 일정, 노트가 이어진 곳이다(연결 with).
//!
//! 목록: 위 칩(사람, 장소), 만들기 칸, 활성인 것(최근에 이어진 것이 위), 접은 「보관」(다시 활성). 줄은 이름, 소속(사람),
//! 열린 일, 마지막으로 이어진 날이다(옛 화면과 같은 내용).
//! 화면: 머리(이름, 종류, 열린 일, 마지막으로 이어진 날), 정보 칸(소속, 메모, 보관이면 상태), 고치기(이름, 상태, 소속, 메모),
//! 이어진 할 일과 끝낸 일, 이어진 일정, 이어진 노트, 언급된 글, 변경 기록. 장소는 일정이 먼저다. 작업일지 칸은 없다(옛 화면과 같다).
//! 아래 적기 칸은 이 사람(장소)과 이은 할 일이다(사는 곳 없이). 넓은 화면(1200 이상)은 목록 | 내용 두 칸이다.
//!
//! 읽기는 옛 화면과 같은 API 다: `GET /projects?subkinds=person,place,client,project&all=1`(소속 이름과 고르기 때문에 거래처와
//! 프로젝트도 읽는다), `GET /project?id=`(`core.project_page`. 사람, 장소면 with 로 이어진 것이 든다), `GET /changes?id=`,
//! `GET /types`(틀 사람, 장소의 상태). 쓰기는 `crate::people_write` 다. API, DB 함수, 마이그레이션은 바꾸지 않았다.

use engram_core::json::Value;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Chip, Close, Doc, Kind, Pair, Row, Section, Tab, Toast, Tri, You, act_value, inline};
use crate::guard::Caller;
use crate::icons::Icon;
use crate::role;
use crate::views::now::{self, Ctx, Flash};
use crate::views::projects::{self, CHANGES_LIMIT, DONE_TOP, NOTES_TOP};
use crate::views::stars;
use crate::words;

pub const PATH: &str = "/people";
pub const PREFIX: &str = "/people/";
/// 이름 칸 한도(옛 화면 칸과 같다).
pub const NAME_MAX: usize = 200;
/// 메모 칸 한도(옛 화면 칸과 같다).
pub const MEMO_MAX: usize = 2000;
/// 틀 칸 이름(마이그레이션 088): 소속(거래처나 프로젝트 행 번호, 사람만), 메모.
pub const ORG_KEY: &str = "소속";
pub const MEMO_KEY: &str = "메모";
/// 틀 사람, 장소의 상태(088). 틀을 못 읽으면 이것이다.
pub const STATUSES: [&str; 2] = ["활성", "보관"];
const LIST_Q: &str = "/projects?subkinds=person,place,client,project&all=1";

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

/// `/people/7`, `/people/7.md` 의 번호.
pub fn id_of(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(PREFIX)?;
    let id = rest.strip_suffix(".md").or_else(|| rest.strip_suffix(".json")).unwrap_or(rest);
    projects::digits(id).then_some(id)
}

pub fn page_href(id: &str) -> String {
    format!("{PREFIX}{id}")
}

// --- 종류 ---

/// 사람이나 장소(칩).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Person,
    Place,
}

impl Who {
    pub const ALL: [Who; 2] = [Who::Person, Who::Place];

    pub fn code(self) -> &'static str {
        match self {
            Who::Person => "person",
            Who::Place => "place",
        }
    }

    pub fn of(code: &str) -> Option<Who> {
        Who::ALL.into_iter().find(|x| x.code() == code)
    }

    pub fn word(self) -> &'static str {
        match self {
            Who::Person => words::LINK_PERSON,
            Who::Place => words::LINK_PLACE,
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Who::Person => Kind::Person,
            Who::Place => Kind::Place,
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Who::Person => Icon::Person,
            Who::Place => Icon::Pin,
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            Who::Person => words::WHO_NEW_PERSON,
            Who::Place => words::WHO_NEW_PLACE,
        }
    }

    pub fn empty(self) -> &'static str {
        match self {
            Who::Person => words::WHO_EMPTY_PERSON,
            Who::Place => words::WHO_EMPTY_PLACE,
        }
    }

    /// 아래 적기 칸의 안내 글.
    pub fn capture(self) -> &'static str {
        match self {
            Who::Person => words::CAP_PERSON_PLACEHOLDER,
            Who::Place => words::CAP_PLACE_PLACEHOLDER,
        }
    }

    /// 그 종류 목록 주소(돌아갈 곳).
    pub fn href(self) -> String {
        match self {
            Who::Person => PATH.to_owned(),
            Who::Place => format!("{PATH}?kind=place"),
        }
    }
}

/// 쓰고 돌아갈 곳(목록 둘과 사람 화면만). 모르는 값이면 목록이다.
pub fn back_of(b: Option<&str>) -> String {
    match b {
        Some(b) if Who::ALL.iter().any(|x| x.href() == b) => b.to_owned(),
        Some(b) if id_of(b).is_some_and(|i| page_href(i) == b) => b.to_owned(),
        _ => PATH.to_owned(),
    }
}

/// 보관한 것(단계 보관). 보관하면 @ 후보에서 빠진다.
pub fn kept(stage: &str) -> bool {
    stage == "보관"
}

// --- 목록 줄 ---

/// 사람, 장소 하나(`core.project_lists`).
#[derive(Clone, Debug)]
pub struct Man {
    pub id: String,
    pub name: String,
    pub who: Who,
    pub status: String,
    pub stage: String,
    /// 남은 할 일과 막힌 할 일.
    pub open: usize,
    /// 마지막으로 잇거나 본문에서 부른 날(봇 기록은 세지 않는다).
    pub last: Option<Date>,
    /// 소속(번호, 이름). 목록에 없는 행이면 없다.
    pub org: Option<(String, String)>,
}

/// 소속 칸 값(행 번호). 글자 번호도 받는다.
pub fn org_id(props: &Value) -> Option<String> {
    match get(props, ORG_KEY) {
        Some(Value::Int(n)) => Some(n.clone()),
        Some(Value::Str(x)) if projects::digits(x) => Some(x.clone()),
        _ => None,
    }
}

/// 메모 칸 글.
pub fn memo_of(props: &Value) -> String {
    s(props, MEMO_KEY).unwrap_or("").to_owned()
}

/// 소속으로 고를 수 있는 행(거래처, 프로젝트): 번호와 이름, 살아 있는지.
#[derive(Clone, Debug)]
pub struct Org {
    pub id: String,
    pub name: String,
    pub client: bool,
    pub live: bool,
}

pub fn orgs_of(data: &Value) -> Vec<Org> {
    let mut out: Vec<Org> = ["client", "project"]
        .into_iter()
        .flat_map(|k| list(data, k).iter().map(move |p| (k, p)))
        .filter_map(|(k, p)| {
            let name = s(p, "name")?.to_owned();
            (name != engram_core::INBOX).then_some(())?;
            Some(Org { id: int(p, "id")?, name, client: k == "client", live: projects::live(s(p, "stage").unwrap_or("")) })
        })
        .collect();
    out.sort_by(|a, b| b.client.cmp(&a.client).then_with(|| a.name.cmp(&b.name)));
    out
}

pub fn men_of(web: &Web, data: &Value, who: Who, orgs: &[Org]) -> Vec<Man> {
    let mut out: Vec<Man> = list(data, who.code())
        .iter()
        .filter_map(|p| {
            let props = get(p, "props").cloned().unwrap_or(Value::Null);
            let org = org_id(&props).and_then(|i| orgs.iter().find(|o| o.id == i)).map(|o| (o.id.clone(), o.name.clone()));
            Some(Man {
                id: int(p, "id")?,
                name: s(p, "name")?.to_owned(),
                who,
                status: s(p, "status").unwrap_or("").to_owned(),
                stage: s(p, "stage").unwrap_or("").to_owned(),
                open: count(p, "todo") + count(p, "blocked"),
                last: projects::stamp_day(web, p, "last_at"),
                org: org.filter(|_| who == Who::Person),
            })
        })
        .collect();
    // 최근에 이어진 것이 위(옛 화면과 같다), 이은 적 없는 것은 이름 차례로 맨 뒤
    out.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.name.cmp(&b.name)));
    out
}

fn base_row(m: &Man) -> Row {
    let mut r = Row::new(m.who.kind(), m.name.clone());
    r.id = Some(m.id.clone());
    r.href = Some(page_href(&m.id));
    if let Some((_, o)) = &m.org {
        r.meta.push(o.clone());
    }
    r
}

/// 활성 줄: 소속, 열린 일, 마지막으로 이어진 날.
pub fn live_row(m: &Man, today: Date) -> Row {
    let mut r = base_row(m);
    if m.open > 0 {
        r.meta.push(words::who_open(m.open));
    }
    if let Some(d) = m.last {
        r.meta.push(words::date_short(d, today.year()));
    }
    r
}

/// 보관 줄: 소속과 「다시 활성」.
fn kept_row(m: &Man, can: bool, back: &str) -> Row {
    let mut r = base_row(m);
    if can {
        r.acts = stage_act(&m.id, "live", words::ACT_WHO_RESUME, false, back).into_iter().collect();
    }
    r
}

fn stage_act(id: &str, to: &'static str, label: &'static str, primary: bool, back: &str) -> Option<Act> {
    Act::new(find("who_stage"), &[id], primary).map(|a| a.named(label).with("to", Some(to.to_owned())).with("back", Some(back.to_owned())))
}

/// 목록 화면 하나(한 종류).
#[derive(Clone, Debug)]
pub struct ListView {
    pub who: Who,
    /// 활성인 수(머리의 수).
    pub live: usize,
    pub chips: Vec<Chip>,
    pub new: Option<Act>,
    pub rows: Vec<Row>,
    pub kept: Vec<Row>,
}

impl ListView {
    pub fn all_rows(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().chain(self.kept.iter())
    }

    pub fn acts(&self) -> Vec<&Act> {
        self.new.iter().chain(self.all_rows().flat_map(|r| r.acts.iter())).collect()
    }

    /// 고른 줄을 표시한다(넓은 화면 왼쪽 목록).
    fn pick(&mut self, id: &str) {
        for r in self.rows.iter_mut().chain(self.kept.iter_mut()) {
            r.sel = r.id.as_deref() == Some(id);
        }
    }
}

pub fn chips(who: Who) -> Vec<Chip> {
    Who::ALL.into_iter().map(|x| Chip { code: x.code(), label: x.word().to_owned(), count: None, href: x.href(), here: x == who }).collect()
}

/// 한 종류의 목록. `can` 은 쓸 수 있는 사람(만들기와 줄의 단추).
pub fn list_view(all: &[Man], who: Who, today: Date, can: bool) -> ListView {
    let back = who.href();
    let mine: Vec<&Man> = all.iter().filter(|m| m.who == who).collect();
    let rows: Vec<Row> = mine.iter().filter(|m| !kept(&m.stage)).map(|m| live_row(m, today)).collect();
    let new = can
        .then(|| Act::new(find("who_new"), &[], true))
        .flatten()
        .map(|a| crate::once::keyed(a.with("subkind", Some(who.code().to_owned()))));
    ListView {
        who,
        live: rows.len(),
        chips: chips(who),
        new,
        rows,
        kept: mine.iter().filter(|m| kept(&m.stage)).map(|m| kept_row(m, can, &back)).collect(),
    }
}

// --- 사람 화면 ---

/// 고치기 양식. 이름, 상태(활성, 보관), 소속(사람만, 거래처와 프로젝트 가운데), 메모.
#[derive(Clone, Debug)]
pub struct EditForm {
    pub act: Act,
    pub name: String,
    pub status: String,
    pub statuses: Vec<String>,
    /// 소속 고르기(사람만).
    pub org: Option<OrgPick>,
    pub memo: String,
    pub cancel: String,
}

/// 소속 고르기: 지금 값(행 번호, 없으면 빈 글)과 고를 거래처, 프로젝트(번호, 이름).
#[derive(Clone, Debug)]
pub struct OrgPick {
    pub now: String,
    pub clients: Vec<(String, String)>,
    pub projects: Vec<(String, String)>,
}

/// 사람(장소) 화면 하나.
#[derive(Clone, Debug)]
pub struct PageView {
    pub id: String,
    pub name: String,
    pub who: Who,
    pub version: String,
    pub meta: Vec<String>,
    pub facts: Vec<(&'static str, String, Option<String>)>,
    pub edit_href: Option<String>,
    pub edit: Option<EditForm>,
    pub old: Option<String>,
    pub tasks: Section,
    pub done: Vec<Row>,
    pub done_more: usize,
    pub events: Option<Section>,
    pub notes: Option<Section>,
    pub said: Option<Section>,
    pub changes: Vec<Row>,
    pub changes_full: bool,
}

impl PageView {
    pub fn sections(&self) -> impl Iterator<Item = &Section> {
        [Some(&self.tasks), self.events.as_ref(), self.notes.as_ref(), self.said.as_ref()].into_iter().flatten()
    }

    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.sections().flat_map(Section::rows).chain(self.done.iter()).chain(self.changes.iter())
    }

    pub fn acts(&self) -> Vec<&Act> {
        let mut out: Vec<&Act> = self.edit.iter().map(|e| &e.act).collect();
        out.extend(self.rows().flat_map(|r| r.acts.iter()));
        out
    }

    /// 넓은 화면 오른쪽 칸(목록 화면에 고른 것). 고치기 양식은 열지 않는다.
    fn shown(mut self) -> PageView {
        self.edit = None;
        self
    }
}

/// 틀의 상태 이름들(`GET /types` 의 틀 사람, 장소). 못 읽으면 활성, 보관이다.
pub fn statuses_of(type_name: Option<&str>, types: &Value) -> Vec<String> {
    let rows: &[Value] = match types {
        Value::List(l) => l,
        _ => list(types, "types"),
    };
    let got: Vec<String> = type_name
        .and_then(|t| rows.iter().find(|x| s(x, "name") == Some(t)))
        .map(|t| list(t, "statuses").iter().filter_map(|x| s(x, "value").map(str::to_owned)).collect())
        .unwrap_or_default();
    if got.is_empty() { STATUSES.map(str::to_owned).to_vec() } else { got }
}

/// 화면에 쓰는 것.
pub struct Read<'a> {
    pub page: &'a Value,
    pub changes: Option<&'a Value>,
    /// 목록의 이 줄(마지막으로 이어진 날).
    pub row: Option<&'a Man>,
    /// 소속 이름과 고르기.
    pub orgs: &'a [Org],
    /// 고치기 양식(연 때만): 틀의 상태.
    pub edit: Option<&'a Value>,
}

pub fn page_view(web: &Web, r: &Read<'_>, you: &You) -> PageView {
    let c = Ctx::at(web);
    let today = c.today;
    let p = get(r.page, "project").cloned().unwrap_or(Value::Null);
    let id = int(&p, "id").unwrap_or_default();
    let here = page_href(&id);
    let name = s(&p, "name").unwrap_or("").to_owned();
    let who = s(&p, "subkind").and_then(Who::of).unwrap_or(Who::Person);
    let version = int(&p, "version").unwrap_or_default();
    let can = you.can_write() && you.can(find("who_set"));
    let open = list(r.page, "todo").len() + list(r.page, "blocked").len();
    let mut meta = vec![who.word().to_owned()];
    if open > 0 {
        meta.push(words::who_open(open));
    }
    if let Some(l) = r.row.and_then(|x| x.last) {
        meta.push(words::who_last(&stars::day_text(l, today)));
    }
    let status = s(&p, "status").unwrap_or("").to_owned();
    let stage = s(&p, "stage").unwrap_or("");
    let props = get(&p, "props").cloned().unwrap_or(Value::Null);
    let org_now = org_id(&props).filter(|_| who == Who::Person);
    let mut facts: Vec<(&'static str, String, Option<String>)> = Vec::new();
    if let Some(o) = org_now.as_ref().and_then(|i| r.orgs.iter().find(|o| &o.id == i)) {
        facts.push((words::WHO_ORG, o.name.clone(), Some(projects::page_href(&o.id))));
    }
    let memo = memo_of(&props);
    if !memo.trim().is_empty() {
        facts.push((words::WHO_MEMO, memo.trim().to_owned(), None));
    }
    // 활성은 당연한 상태라 적지 않는다(보관만)
    if kept(stage) {
        facts.push((words::PJ_STATUS, status.clone(), None));
    }
    let edit = match (can, r.edit) {
        (true, Some(types)) => Act::new(find("who_set"), &[&id], true).map(|act| {
            let mut statuses = statuses_of(s(&p, "type").filter(|t| !t.is_empty()), types);
            if !status.is_empty() && !statuses.contains(&status) {
                statuses.insert(0, status.clone());
            }
            // 소속 고르기: 살아 있는 거래처와 프로젝트, 지금 소속(끝났어도)
            let pick = |client: bool| -> Vec<(String, String)> {
                r.orgs
                    .iter()
                    .filter(|o| o.client == client && (o.live || org_now.as_deref() == Some(o.id.as_str())))
                    .map(|o| (o.id.clone(), o.name.clone()))
                    .collect()
            };
            EditForm {
                act: act.with("v", Some(version.clone())),
                name: name.clone(),
                status: status.clone(),
                statuses,
                org: (who == Who::Person).then(|| OrgPick {
                    now: org_now.clone().unwrap_or_default(),
                    clients: pick(true),
                    projects: pick(false),
                }),
                memo: memo.clone(),
                cancel: here.clone(),
            }
        }),
        _ => None,
    };
    let tasks =
        projects::section(role::WHO_TASKS, words::SEC_WHO_TASKS, None, projects::task_rows(&c, r.page, &here), words::PJ_TASKS_EMPTY);
    let done_all = projects::done_rows(r.page);
    let done_more = done_all.len().saturating_sub(DONE_TOP);
    let events = projects::event_rows(list(r.page, "events"), today);
    let notes_all: Vec<Row> = list(r.page, "notes").iter().map(|x| projects::item_row(web, x, Kind::Note, today)).collect();
    let notes = (!notes_all.is_empty()).then(|| {
        let mut n = projects::section(
            role::WHO_NOTES,
            words::SEC_WHO_NOTES,
            Some(words::SEC_PJ_NEWEST),
            notes_all.iter().take(NOTES_TOP).cloned().collect(),
            words::PJ_EMPTY_ROWS,
        );
        n.more = notes_all.len().saturating_sub(NOTES_TOP);
        n
    });
    let said = projects::said_rows(r.page);
    let changes = r.changes.map(|c| projects::change_rows(web, c, &id, today)).unwrap_or_default();
    PageView {
        name,
        who,
        version,
        meta,
        facts,
        edit_href: can.then(|| format!("{here}?edit=1")),
        edit,
        old: web.cfg.old_url.as_deref().map(|o| format!("{}/project/{id}", o.trim_end_matches('/'))),
        tasks,
        done: done_all.into_iter().take(DONE_TOP).collect(),
        done_more,
        events: (!events.is_empty())
            .then(|| projects::section(role::WHO_EVENTS, words::SEC_WHO_EVENTS, None, events, words::PJ_EMPTY_ROWS)),
        notes,
        said: (!said.is_empty()).then(|| projects::section(role::WHO_SAID, words::SEC_PJ_SAID, None, said, words::PJ_EMPTY_ROWS)),
        changes_full: changes.len() >= CHANGES_LIMIT,
        changes,
        id,
    }
}

// --- 알림 ---

/// 주소로 받는 알림 코드(해낸 것).
pub const DID_CODES: [&str; 4] = ["who_made", "who_saved", "who_kept", "who_resumed"];
/// 주소로 받는 알림 코드(거절).
pub const SAY_CODES: &[&str] = &[
    "who_bad_name",
    "who_name_taken",
    "who_same",
    "who_bad_org",
    "who_bad",
    "who_gone",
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
        return Some(Toast { code, text: words::who_say(code).to_owned(), warn: true, undo: None });
    }
    let code = did.and_then(|c| DID_CODES.iter().find(|x| **x == c))?;
    Some(Toast { code, text: words::who_did(code).to_owned(), warn: false, undo: None })
}

// --- 읽기 ---

/// 주소의 물음.
#[derive(Default)]
pub struct Ask<'a> {
    pub kind: Option<&'a str>,
    pub edit: bool,
    pub flash: Flash<'a>,
}

fn fail(e: &ApiFail) -> Doc {
    let (code, why) = e.status();
    Doc::fail(code, why, None)
}

async fn read_list(web: &Web, b: Option<String>) -> Result<Value, ApiFail> {
    web.api.get(b, LIST_Q.to_owned()).await
}

/// 목록 화면(`/people`, `?kind=place`). 넓은 화면은 오른쪽에 맨 위 줄을 연다.
pub async fn list_page(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    let Some(kind) = Who::of(ask.kind.unwrap_or("person")) else { return Doc::fail(404, "not_found", None) };
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let data = match read_list(web, b.clone()).await {
        Ok(x) => x,
        Err(e) => return fail(&e),
    };
    let today = projects::today_of(web);
    let can = you.can_write() && you.can(find("who_new"));
    let orgs = orgs_of(&data);
    let all = men_of(web, &data, kind, &orgs);
    let mut view = list_view(&all, kind, today, can);
    let mut d = Doc::page(PATH, words::WHO_TITLE, Tab::Stars, you.clone());
    // 넓은 화면: 맨 위 활성인 것(없으면 보관의 첫 줄)
    let first = view.all_rows().find_map(|r| r.id.clone());
    let mut detail = Vec::new();
    if let Some(id) = first {
        let (page, changes) = tokio::join!(
            web.api.get(b.clone(), format!("/project?id={id}")),
            web.api.get(b.clone(), format!("/changes?id={id}&limit={CHANGES_LIMIT}"))
        );
        if let Ok(page) = page {
            let row = all.iter().find(|m| m.id == id);
            let v = page_view(web, &Read { page: &page, changes: changes.as_ref().ok(), row, orgs: &orgs, edit: None }, &you).shown();
            view.pick(&id);
            detail.push(Block::Person(Box::new(v)));
        }
    }
    d.blocks.push(Block::People(Box::new(view)));
    d.tri = Some(Tri { line: Vec::new(), detail, label: words::DETAIL_PERSON, close: None, wide_edit: false, pair: Some(Pair::Detail) });
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.toast = toast(ask.flash.did, ask.flash.say);
    d
}

/// 사람(장소) 화면(`/people/<번호>`). 사람, 장소가 아닌 행은 그 화면으로 넘긴다(`Err` 의 주소).
pub async fn person_page(web: &Web, who: &Caller, id: &str, ask: &Ask<'_>) -> Result<Doc, String> {
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let can = you.can_write() && you.can(find("who_set"));
    // 고치기 양식은 틀의 상태를 더 읽는다
    let types = async { if ask.edit && can { web.api.get(b.clone(), "/types".to_owned()).await.ok() } else { None } };
    let (page, changes, data, types) = tokio::join!(
        web.api.get(b.clone(), format!("/project?id={id}")),
        web.api.get(b.clone(), format!("/changes?id={id}&limit={CHANGES_LIMIT}")),
        read_list(web, b.clone()),
        types
    );
    let page = match page {
        Ok(p) => p,
        Err(ApiFail::Refused(404, _)) => return Ok(Doc::fail(404, "not_found", None)),
        Err(e) => return Ok(fail(&e)),
    };
    let p = get(&page, "project").cloned().unwrap_or(Value::Null);
    let Some(kind) = s(&p, "subkind").and_then(Who::of) else { return Err(projects::page_href(id)) };
    let today = projects::today_of(web);
    let data = data.unwrap_or(Value::Null);
    let orgs = orgs_of(&data);
    let men = men_of(web, &data, kind, &orgs);
    let types = types.unwrap_or(Value::Null);
    let read = Read {
        page: &page,
        changes: changes.as_ref().ok(),
        row: men.iter().find(|x| x.id == id),
        orgs: &orgs,
        edit: (ask.edit && can).then_some(&types),
    };
    let view = page_view(web, &read, &you);
    let title = format!("{} | {}", view.name, kind.word());
    let mut d = Doc::page(page_href(id), title, Tab::Stars, you);
    let mut left = list_view(&men, kind, today, can);
    left.pick(id);
    d.blocks.push(Block::Person(Box::new(view)));
    d.tri = Some(Tri {
        line: vec![Block::People(Box::new(left))],
        detail: Vec::new(),
        label: words::DETAIL_PERSON,
        close: Some(Close { href: kind.href(), label: words::DETAIL_LIST, icon: kind.icon() }),
        wide_edit: false,
        pair: Some(Pair::Detail),
    });
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.capture_with = Some((id.to_owned(), kind.capture()));
    d.toast = toast(ask.flash.did, ask.flash.say).or_else(|| now::toast_at(&d, &ask.flash, Some(&page_href(id))));
    Ok(d)
}

// --- .json, .md ---

fn rows_json(rows: &[Row]) -> Value {
    Value::List(rows.iter().map(crate::doc::row_json).collect())
}

fn opt_act(a: Option<&Act>) -> Value {
    a.map_or(Value::Null, act_value)
}

pub fn list_json(v: &ListView) -> Value {
    Value::dict([
        ("role", Value::str(role::PEOPLE)),
        ("kind", Value::str(v.who.code())),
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
        ("rows", rows_json(&v.rows)),
        ("kept", rows_json(&v.kept)),
    ])
}

pub fn list_md(v: &ListView) -> String {
    let mut out = format!("## {} ({})\n\n", v.who.word(), v.live);
    out.push_str(&v.chips.iter().map(|c| format!("[{}]({})", c.label, c.href)).collect::<Vec<_>>().join(" | "));
    out.push_str("\n\n");
    if v.rows.is_empty() {
        out.push_str(&format!("{}\n\n", v.who.empty()));
    }
    for r in &v.rows {
        crate::doc::row_md(&mut out, r);
    }
    if !v.rows.is_empty() {
        out.push('\n');
    }
    if !v.kept.is_empty() {
        out.push_str(&format!("### {}\n\n", words::WHO_KEPT));
        for r in &v.kept {
            crate::doc::row_md(&mut out, r);
        }
        out.push('\n');
    }
    if v.new.is_some() {
        out.push_str(&format!("{}: POST {PATH} (subkind={}, name)\n", words::ACT_WHO_NEW, v.who.code()));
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
            ("org", e.org.as_ref().map_or(Value::Null, |o| Value::str(&o.now))),
            ("memo", Value::str(&e.memo)),
        ])
    });
    Value::dict([
        ("role", Value::str(role::PERSON)),
        ("id", Value::str(&v.id)),
        ("name", Value::str(&v.name)),
        ("kind", Value::str(v.who.code())),
        ("version", Value::str(&v.version)),
        ("meta", Value::List(v.meta.iter().map(Value::str).collect())),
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
        ("old", v.old.as_deref().map_or(Value::Null, Value::str)),
        ("sections", Value::List(v.sections().map(crate::doc::section_json).collect())),
        ("done", rows_json(&v.done)),
        ("done_more", Value::int(v.done_more as i128)),
        ("changes", rows_json(&v.changes)),
    ])
}

/// 쪽 머리(`# 이름 / 사람`) 아래에 붙는다.
pub fn page_md(v: &PageView) -> String {
    let mut out = String::new();
    if !v.meta.is_empty() {
        out.push_str(&format!("{}\n\n", v.meta.join(" | ")));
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
        if sec.role == role::WHO_TASKS && !v.done.is_empty() {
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
        let fields = if v.who == Who::Person { "v, name, status, org, memo" } else { "v, name, status, memo" };
        out.push_str(&format!("{}: POST {PREFIX}{} ({fields})\n\n", words::ACT_WHO_SET, v.id));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_and_back() {
        assert_eq!(id_of("/people/7"), Some("7"));
        assert_eq!(id_of("/people/7.md"), Some("7"));
        assert_eq!(id_of("/people/x"), None);
        assert_eq!(id_of("/people/"), None);
        assert_eq!(back_of(Some("/people?kind=place")), "/people?kind=place");
        assert_eq!(back_of(Some("/people/9")), "/people/9");
        assert_eq!(back_of(Some("https://x.example/people")), PATH);
        assert_eq!(back_of(None), PATH);
        assert_eq!(Who::of("place"), Some(Who::Place));
        assert_eq!(Who::of("client"), None);
    }

    #[test]
    fn org_is_a_row_number() {
        let props = engram_core::json::loads(r#"{"소속": 12, "메모": "화요일 통화"}"#).unwrap();
        assert_eq!(org_id(&props).as_deref(), Some("12"));
        assert_eq!(memo_of(&props), "화요일 통화");
        let text = engram_core::json::loads(r#"{"소속": "15"}"#).unwrap();
        assert_eq!(org_id(&text).as_deref(), Some("15"));
        assert_eq!(org_id(&Value::Null), None);
        assert_eq!(statuses_of(Some("사람"), &Value::Null), vec!["활성".to_owned(), "보관".to_owned()]);
    }
}
