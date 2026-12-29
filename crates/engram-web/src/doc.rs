//! 화면 한 장의 내용. 화면(`views`)은 이것만 만들고, HTML(`parts`)·.md·.json 은 같은 내용을 셋으로 그린다.
//! 그래서 세 형식의 id·종류·동작이 늘 같다(시험 `formats_agree`).

use engram_core::json::{Value, dumps_indent};

use crate::actions::{Action, BotLimit, Who as ActWho};
use crate::config::Badge;
use crate::role;
use crate::words;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Who {
    Me,
    Bot { actor: String, name: String, badge: Badge },
}

impl Who {
    pub fn name(&self) -> &str {
        match self {
            Who::Me => words::ME,
            Who::Bot { name, .. } => name,
        }
    }

    fn json(&self) -> Value {
        match self {
            Who::Me => Value::dict([("kind", Value::str("me"))]),
            Who::Bot { actor, name, .. } => {
                Value::dict([("kind", Value::str("bot")), ("actor", Value::str(actor)), ("name", Value::str(name))])
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Task,
    TaskDone,
    Note,
    Log,
    Event,
    Proposal,
    Changes,
    /// 별자리의 별(영역).
    Star,
    /// 아직 새 화면에 없어 옛 화면에서 여는 화면(`/old`).
    Screen,
    /// 사람(잇기 양식의 고를 줄, 사람 목록과 화면).
    Person,
    /// 장소(사람과 장소 목록, 장소 화면).
    Place,
    /// 프로젝트, 거래처, 저장소(`/projects`).
    Project,
    /// 사람이나 봇이 항목을 바꾼 기록 한 줄(프로젝트 화면 「변경 기록」).
    History,
}

impl Kind {
    pub fn code(self) -> &'static str {
        match self {
            Kind::Task => "task",
            Kind::TaskDone => "task_done",
            Kind::Note => "note",
            Kind::Log => "log",
            Kind::Event => "event",
            Kind::Proposal => "proposal",
            Kind::Changes => "changes",
            Kind::Star => "star",
            Kind::Screen => "screen",
            Kind::Person => "person",
            Kind::Place => "place",
            Kind::Project => "project",
            Kind::History => "history",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Kind::Task => words::KIND_TASK,
            Kind::TaskDone => words::KIND_TASK_DONE,
            Kind::Note => words::KIND_NOTE,
            Kind::Log => words::KIND_LOG,
            Kind::Event => words::KIND_EVENT,
            Kind::Proposal => words::KIND_PROPOSAL,
            Kind::Changes => words::KIND_CHANGES,
            Kind::Star => words::KIND_STAR,
            Kind::Screen => words::KIND_SCREEN,
            Kind::Person => words::LINK_PERSON,
            Kind::Place => words::LINK_PLACE,
            Kind::Project => words::KIND_PROJECT,
            Kind::History => words::KIND_HISTORY,
        }
    }
}

/// 줄 하나에 붙은 동작. 경로는 동작 표(`actions`)에서 채운 것이다.
#[derive(Clone, Debug)]
pub struct Act {
    pub action: &'static Action,
    pub path: String,
    /// 주 단추(검은 채움). 줄마다 하나.
    pub primary: bool,
    /// 함께 보낼 칸(양식의 숨은 칸, .json 의 `fields`). 예: 읽은 판 `v`.
    pub fields: Vec<(&'static str, String)>,
    /// 이 자리에서만 쓰는 단추 글자(같은 동작을 화면에 따라 달리 부를 때). 없으면 동작 표의 글자다.
    pub named: Option<&'static str>,
}

impl Act {
    pub fn new(action: &'static Action, values: &[&str], primary: bool) -> Option<Act> {
        Some(Act { action, path: action.path_with(values)?, primary, fields: Vec::new(), named: None })
    }

    /// 단추 글자를 이 자리에서만 바꾼다. 예: 고친 글을 다시 보낼 때 「리베레토로 보내기」 대신 「고친 글 보내기」.
    pub fn named(mut self, label: &'static str) -> Act {
        self.named = Some(label);
        self
    }

    /// 단추 글자.
    pub fn label(&self) -> &'static str {
        self.named.unwrap_or(self.action.label)
    }

    pub fn with(mut self, name: &'static str, value: Option<String>) -> Act {
        if let Some(v) = value {
            self.fields.push((name, v));
        }
        self
    }
}

/// 보는 사람. 화면은 쓸 수 있는 사람에게만 입력 칸과 동작 단추를 그린다(막는 것은 서버다).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct You {
    /// `local`, `device`, `human`, `bot`.
    pub code: &'static str,
    /// 보기만인 까닭 코드(`local_read_only`, `device_read_only`). 쓸 수 있으면 없다.
    pub read_only: Option<&'static str>,
    /// 기기를 확인하지 못한 까닭(`not_listed`, `whois_timeout` 등).
    pub note: Option<&'static str>,
}

impl You {
    pub fn of(c: &crate::guard::Caller) -> You {
        let note = match c {
            crate::guard::Caller::Device { why, .. } => Some(*why),
            _ => None,
        };
        You { code: c.code(), read_only: c.read_only(), note }
    }

    /// 거절 페이지처럼 누가 보는지 모르는 곳. 아무것도 쓰지 못한다.
    pub fn nobody() -> You {
        You { code: "unknown", read_only: Some("local_read_only"), note: None }
    }

    /// 이 동작을 그릴까. 사람은 사람만·둘 다, 봇은 둘 다·봇만.
    pub fn can(&self, a: &Action) -> bool {
        match self.code {
            "human" => a.who != ActWho::Bot,
            "bot" => a.who != ActWho::Human,
            _ => false,
        }
    }

    pub fn can_write(&self) -> bool {
        self.read_only.is_none() && matches!(self.code, "human" | "bot")
    }
}

/// 쓰고 난 뒤 잠깐 뜨는 알림. HTML 에만 있다(봇은 쓰기의 답을 바로 받는다).
#[derive(Clone, Debug)]
pub struct Toast {
    pub code: &'static str,
    pub text: String,
    pub warn: bool,
    pub undo: Option<Act>,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub id: Option<String>,
    pub kind: Kind,
    pub title: String,
    /// 앞 칸의 시각(`13:20`). 없으면 비운다.
    pub time: Option<String>,
    pub who: Option<Who>,
    /// 둘째 줄에 ` | ` 로 잇는 짧은 글.
    pub meta: Vec<String>,
    /// 제안 본문처럼 줄 아래에 보이는 글(이미 자른 것).
    pub body: Option<String>,
    pub acts: Vec<Act>,
    pub done: bool,
    /// 지난 날짜·막힘처럼 사람이 볼 것. 색이 아니라 글자(meta)와 아이콘으로 알린다.
    pub flagged: bool,
    /// 제목을 누르면 갈 곳(아직 새 화면이 없는 항목은 옛 화면).
    pub href: Option<String>,
    /// 넓은 화면에서 가운데 칸에 열린 줄. HTML 에만 그린다.
    pub sel: bool,
    /// 제목 주소가 엔그램 밖이다(리베레토 글). 새 창으로 열고 이 화면의 주소를 넘기지 않는다.
    pub away: bool,
}

impl Row {
    pub fn new(kind: Kind, title: impl Into<String>) -> Row {
        Row {
            id: None,
            kind,
            title: title.into(),
            time: None,
            who: None,
            meta: Vec::new(),
            body: None,
            acts: Vec::new(),
            done: false,
            flagged: false,
            href: None,
            sel: false,
            away: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub label: Option<String>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// 줄 목록.
    List,
    /// 지난 것: 한 단 어두운 바탕.
    Past,
    /// 묻는 카드(왼쪽 강조선).
    Ask,
}

/// 다른 화면으로 가는 누르는 줄 묶음(공용 부품 `link_row` 를 줄마다 쓴다). 줄 전체가 링크이고 오른쪽에 화살표가 있다.
#[derive(Clone, Debug)]
pub struct LinkRows {
    pub role: &'static str,
    /// 묶음의 이름(읽어 주기, `aria-label`).
    pub label: &'static str,
    /// (글자, 주소).
    pub rows: Vec<(&'static str, String)>,
}

#[derive(Clone, Debug)]
pub struct Section {
    pub role: &'static str,
    pub title: &'static str,
    pub note: Option<&'static str>,
    pub style: Style,
    pub groups: Vec<Group>,
    pub empty: &'static str,
    /// 보이지 않은 줄 수.
    pub more: usize,
    /// 다음 쪽 주소(별 판의 노트처럼 쪽으로 읽는 구역).
    pub next: Option<String>,
    /// 「n개 더」를 누르면 갈 곳(다 보는 화면). 없으면 글자로만 보인다.
    pub more_href: Option<String>,
}

impl Section {
    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.groups.iter().flat_map(|g| g.rows.iter())
    }
}

#[derive(Clone, Debug)]
pub struct NowBar {
    /// `13:20`
    pub time: String,
    /// `12월 28일 월요일`
    pub date: String,
    /// RFC 3339
    pub at: String,
    pub waiting: usize,
}

#[derive(Clone, Debug)]
pub struct Lane {
    pub who: Who,
    /// 하루 안의 자리(0..=1000).
    pub marks: Vec<u16>,
}

#[derive(Clone, Debug)]
pub struct Score {
    pub lanes: Vec<Lane>,
    /// 지금의 자리(0..=1000).
    pub now: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub level: Level,
    /// 영문 까닭 코드(.json 의 error 와 같은 것).
    pub code: &'static str,
    pub text: String,
    /// (글자, 주소)
    pub link: Option<(String, String)>,
}

/// 기기 승인 칸(`seat`). 승인받을 화면과 승인하는 사람 기기 화면이 같은 부품을 쓴다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeatBox {
    /// 승인을 요청할 수 있다(보기만인 사람 화면).
    Start,
    /// 요청했다. 사람 기기에 넣을 숫자. `again` 은 확인을 눌렀는데 아직인 것.
    Waiting { code: String, approved: bool, again: bool },
    /// 사람 기기 화면: 기다리는 요청이 있다. 숫자를 넣어 승인한다.
    Approve { waiting: usize },
    /// 쓸 수 없다(까닭 코드).
    Off { why: &'static str },
}

#[derive(Clone, Debug)]
pub enum Block {
    Item(Box<ItemView>),
    Proposal(Box<ProposalView>),
    Bot(Box<BotCard>),
    Set(Box<SetView>),
    /// 안쪽 모듈(설정 파일이 켜는 것) 목록.
    Modules(Vec<ModuleLine>),
    /// 바깥 모듈 하나(「연결」 화면의 카드, 모듈 화면의 머리).
    Module(Box<LinkView>),
    Notice(Notice),
    NowBar(NowBar),
    Score(Score),
    Section(Section),
    Seat(SeatBox),
    Fail(FailView),
    /// 별자리 지도(`/about`, 넓은 화면 별 판의 곁).
    Map(Box<MapView>),
    /// 별 하나의 머리(`/about/<별>`, 떠 있는 것, 작은 별, 기억).
    Star(Box<StarHead>),
    /// 별 나누기 양식.
    Split(Box<SplitForm>),
    /// 별 고치기 양식(떼기, 옮기기). 별 판과 항목 화면이 같은 부품이다.
    Fix(Box<FixForm>),
    /// 별 이름 바꾸기 양식.
    Rename(Box<RenameForm>),
    /// 별 합치기 양식(합칠 별 고르기, 미리 보기, 합치기).
    Merge(Box<MergeForm>),
    /// 리베레토로 보낼 글(보내기 전 확인, 보낸 줄 하나).
    Send(Box<SendView>),
    /// 노트 손보기 화면 하나(새 노트, 버전 관리, 태그). 내용과 HTML, .md·.json 은 `notes`.
    Notes(Box<crate::notes::NotesView>),
    /// 노트 목록(`/notes`). 내용과 HTML, .md·.json 은 `note_list`.
    NoteList(Box<crate::note_list::NoteList>),
    /// 회계 화면 하나(받은 내역, 마감). 내용과 .md·.json 은 `ledger`, HTML 은 `parts::ledger`.
    Ledger(Box<crate::ledger::LedgerView>),
    /// 기억 화면(`/about/_memory`, 제안과 확인한 기억, 봇에게 줄 글). 내용과 .md·.json 은 `memory`, HTML 은 `parts::memory`.
    Memory(Box<crate::memory::MemoryView>),
    /// 일정 화면(`/events`, 달·주·사흘 칸과 날짜 목록). 내용과 .md·.json 은 `events`, HTML 은 `parts::cal`.
    Cal(Box<crate::events::CalView>),
    /// 원고 화면(`/write`, 원고 목록, 차례, 글 하나). 내용과 .md·.json 은 `ms`, HTML 은 `parts::ms`.
    Ms(Box<crate::ms::MsView>),
    Types(Box<crate::note_types::TypesView>),
    /// 루틴(`/about/_routines`, 오늘 했음 표시와 루틴 고치기). 내용과 .md·.json 은 `routines`, HTML 은 `parts::routines`.
    Routines(Box<crate::routines::RoutinesView>),
    /// 주간 리뷰의 머리(앞뒤 주, 요약). 구역은 공용 구역(`Section`)이다.
    Review(Box<crate::views::review::ReviewHead>),
    /// 다른 화면으로 가는 누르는 줄 몇 개(공용).
    Links(Box<LinkRows>),
    /// 노트 파일 가져오기(`/notes/import`): 양식과 가져온 결과.
    NoteImport(Box<crate::note_import::ImportView>),
    /// 찾기 칸과 그 아래 거르기 칩(공용 부품). 찾기 화면과 식단 표가 쓴다.
    FindBar(FindBar),
    /// 쪽이 뜬 뒤에 읽는 칸(HTML 에만). 느린 읽기를 쪽 아래에 나중에 붙인다. .md·.json 은 그 자리에 다 읽은 것을 싣는다.
    Later(Later),
    /// 식단 표(`/about/_meals`, 날마다 끼니 칸). 내용과 .md·.json 은 `meals`, HTML 은 `parts::meals`.
    Meals(Box<crate::meals::MealsView>),
    /// 프로젝트 목록(`/projects`, 한 종류). 내용과 .md·.json 은 `views::projects`, HTML 은 `parts::projects`.
    Projects(Box<crate::views::projects::ListView>),
    /// 프로젝트 화면 하나(`/projects/<번호>`).
    Project(Box<crate::views::projects::PageView>),
    /// 사람과 장소 목록(`/people`, 한 종류). 내용과 .md·.json 은 `views::people`, HTML 은 `parts::people`.
    People(Box<crate::views::people::ListView>),
    /// 사람(장소) 화면 하나(`/people/<번호>`).
    Person(Box<crate::views::people::PageView>),
}

/// 찾기 칸(공용 부품). 찾는 말 칸 하나와 찾기 단추(GET 양식), 그 아래 칩 줄. 칩은 거르기이고 누르면 같은 찾는 말로 다시 연다.
#[derive(Clone, Debug)]
pub struct FindBar {
    /// 양식이 가는 곳(GET).
    pub action: String,
    /// 칸 이름(읽는 사람에게만 들린다. 보이는 이름은 칸 안의 흐린 글).
    pub label: &'static str,
    pub placeholder: &'static str,
    pub q: String,
    /// 찾는 말과 함께 보낼 숨은 칸(고른 칩의 값).
    pub keep: Vec<(&'static str, String)>,
    pub chips: Vec<Chip>,
}

/// 쪽이 뜬 뒤 읽어 그 자리를 바꾸는 칸. `href` 는 HTML 조각을 주는 주소다.
#[derive(Clone, Debug)]
pub struct Later {
    pub role: &'static str,
    pub href: String,
}

/// 리베레토로 보낼 글. 보내기 전 확인(`check`)과 보낸 줄 하나(`sent`)가 같은 부품이다. 나갈 제목과 본문은 받는 쪽에 가는
/// 그대로(API 가 바꾼 뒤)이고, 바꾼 것(그림, 푼 링크, 가린 노트, 안쪽 주소)과 막는 까닭을 함께 단다.
#[derive(Clone, Debug)]
pub struct SendView {
    /// `check`, `sent`.
    pub code: &'static str,
    /// 보낸 줄 번호(`sent`).
    pub id: Option<String>,
    /// 보낸 줄의 상태(`sending`, `retry`, `off`, `stopped`, `done`, `cancelled`). 확인 화면은 없다.
    pub state: Option<String>,
    pub title: String,
    pub body: String,
    /// 노트(번호, 제목). 지운 노트면 없다.
    pub note: Option<(String, String)>,
    /// 칸 줄(이름, 값).
    pub fields: Vec<(&'static str, String)>,
    /// 막는 까닭과 상태 풀이.
    pub notes: Vec<Notice>,
    /// 보내기, 다시 보내기, 보내기 취소. 쓸 수 있는 사람에게만 그린다(막는 것은 서버다).
    pub acts: Vec<Act>,
    /// 리베레토에서 열기(받은 쪽이 준 글 주소, 등록한 https 사이트 안의 것만). 새 창으로 연다.
    pub open: Option<String>,
    /// 돌아갈 곳(글자, 주소).
    pub back: (&'static str, String),
    /// 지난번에 보낸 글과 달라진 곳(고친 글 다시 보내기). 있으면 나갈 본문 대신 이것을 먼저 보인다.
    pub diff: Option<SendDiff>,
    /// 동작 단추 위의 한 줄 풀이(예: 안 보내면 또 고칠 때까지 묻지 않음).
    pub hint: Option<String>,
}

/// 글 조각의 표시: 그대로, 빠짐, 들어감.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Same,
    Del,
    Ins,
}

impl Mark {
    pub fn code(self) -> &'static str {
        match self {
            Mark::Same => "cx",
            Mark::Del => "del",
            Mark::Ins => "ins",
        }
    }
}

/// 달라진 곳(공용 부품 [`crate::parts::diff_flow`]). 줄 단위로 견주고 줄 안에서는 바뀐 낱말만 빼고 넣는다.
#[derive(Clone, Debug)]
pub struct SendDiff {
    /// 무엇과 견줬는지(지난번에 보낸 글과 견줌, n곳).
    pub note: String,
    /// 제목이 바뀌었으면 (전, 후).
    pub title: Option<(String, String)>,
    /// 달라진 곳 하나가 조각 묶음 하나다.
    pub pieces: Vec<Vec<(Mark, String)>>,
    /// 다 싣지 못한 곳의 수.
    pub more: usize,
    /// 달라진 곳과 글 전체 사이를 오가는 칩.
    pub chips: Vec<Chip>,
    /// 글 전체를 보는가(칩 「글 전체」).
    pub all: bool,
}

/// 노트 화면의 리베레토 칸. 리베레토 연결이 켜졌고 주인 쪽이 볼 때만 있다.
#[derive(Clone, Debug)]
pub struct SendSide {
    /// `new`(보낸 적 없음), `sent`(보냄), `open`(보내는 중이거나 멈춤).
    pub code: &'static str,
    /// 한 줄 상태(보낸 때, 원본은 리베레토, 보낸 뒤 고침, 멈춘 까닭).
    pub line: Option<String>,
    pub warn: bool,
    /// 가는 길(글자, 주소): 보내기 전 확인 또는 보낼 글 확인.
    pub go: Option<(&'static str, String)>,
    /// 리베레토에서 열기(새 창).
    pub open: Option<String>,
}

/// 지도 위의 별 하나.
#[derive(Clone, Debug)]
pub struct MapStar {
    pub id: String,
    pub name: String,
    pub href: String,
    /// 노트, 남은 할 일, 일정, 일지를 더한 수. 원 크기가 이것을 따른다.
    pub total: usize,
    /// 오늘 걸린 것(날이 온 남은 할 일, 오늘 일정). 있으면 원에 고리를 두르고 글로도 적는다.
    pub today: usize,
    /// 지금 보고 있는 별(넓은 화면 별 판의 곁 지도).
    pub here: bool,
}

/// 칩 하나(링크). 지도 아래 줄과 별 머리의 아래 별 줄이 같은 부품이다.
#[derive(Clone, Debug)]
pub struct Chip {
    pub code: &'static str,
    pub label: String,
    pub count: Option<usize>,
    pub href: String,
    /// 지금 화면이 이 칩이다.
    pub here: bool,
}

/// 별자리 지도. 가운데에 나(큰 별 하나 안이면 그 별), 둘레에 큰 별(아래 별) 8개까지.
#[derive(Clone, Debug)]
pub struct MapView {
    /// 가운데(이름, 주소). 큰 별 안 지도면 그 큰 별이다.
    pub center: (String, String),
    /// 가운데가 지금 보는 별인지(큰 별 판의 곁 지도).
    pub center_here: bool,
    pub stars: Vec<MapStar>,
    pub chips: Vec<Chip>,
}

/// 별 하나의 머리: 위 길(지도, 큰 별), 이름, 수 한 줄, 알림, 나누기 제안, 아래 별 칩.
#[derive(Clone, Debug)]
pub struct StarHead {
    /// 별 번호. 떠 있는 것, 작은 별, 기억 판은 없다.
    pub id: Option<String>,
    pub name: String,
    /// 위 길(이름, 주소). 별자리부터.
    pub crumbs: Vec<(String, String)>,
    pub counts: Vec<String>,
    /// 보관한 별, 별 밖 판의 풀이 같은 한 줄.
    pub note: Option<String>,
    /// 나누기 권하기 카드(아래 별에 없는 노트가 기준을 넘음, 봇이 나누기를 제안함). 맨 위 별에만 있다.
    pub split: Option<SplitCard>,
    /// 나누기 양식을 여는 주소(`?split=1`). 쓸 수 있는 사람이 보는 맨 위 별에만 있다. 사람은 언제든 나눈다.
    pub split_open: Option<String>,
    /// 고치기 양식(`?fix=1`, 노트 떼기·옮기기)과 이름 바꾸기 양식(`?rename=1`)을 여는 주소. 별 판에만 있다.
    pub fix_open: Option<String>,
    pub rename_open: Option<String>,
    /// 합치기 양식을 여는 주소(`?merge=1`). 산 별 판에만 있다.
    pub merge_open: Option<String>,
    /// 다른 별에 합친 보관한 별이면 그 별로 가는 길(글자, 주소).
    pub merged: Option<(String, String)>,
    pub chips: Vec<Chip>,
}

/// 나누기 권하기 카드. 기준을 넘으면 화면이 권하고(`due`), 봇이 남긴 나누기 제안이 있으면 그 제안을 묻는다(`proposal`).
#[derive(Clone, Debug)]
pub struct SplitCard {
    /// `due`, `proposal`.
    pub code: &'static str,
    /// 제안한 봇. 화면이 권할 때는 없다.
    pub who: Option<Who>,
    /// 묻는 글.
    pub ask: String,
    /// 까닭(봇의 글, 기준 풀이).
    pub note: Option<String>,
    /// 옮길 노트의 새것 제목 몇 개.
    pub titles: Vec<String>,
    /// 바로 나누기·넘기기, 또는 받아들이기·나중에·그대로 두기.
    pub acts: Vec<Act>,
    /// 고쳐서 나누는 곳(나누기 양식, 제안의 「고쳐서」).
    pub fix: Option<String>,
    /// 제안 화면 주소.
    pub href: Option<String>,
}

/// 고르기 목록의 칸 하나(공용 부품 `.picks`). 양식에 `name=value` 로 간다.
#[derive(Clone, Debug)]
pub struct Pick {
    pub name: &'static str,
    pub value: String,
    pub label: String,
    pub meta: Vec<String>,
    pub on: bool,
}

/// 별 나누기 양식(`/about/<별>?split=1`). 새 아래 별 이름, 묶음(틀, 태그)과 노트 하나씩 고르기.
#[derive(Clone, Debug)]
pub struct SplitForm {
    pub act: Act,
    pub name: String,
    /// 묶음(`g=type:<틀>`, `g=tag:<태그>`).
    pub groups: Vec<Pick>,
    /// 노트 하나씩(`n=<번호>`). 아래 별에 없는 노트 새것부터 한 쪽.
    pub notes: Vec<Pick>,
    /// 양식에 싣지 못한 더 오래된 노트 수.
    pub more: usize,
    /// 아래 별에 없는 노트 수.
    pub own: usize,
    /// 그만두면 돌아갈 별 판.
    pub cancel: String,
}

/// 옮길 별 고르기의 한 묶음(큰 별과 그 아래 별). 아래 별이 없는 맨 위 별은 이름 없는 묶음에 모은다.
#[derive(Clone, Debug)]
pub struct StarGroup {
    pub label: Option<String>,
    /// (별 번호, 이름)
    pub stars: Vec<(String, String)>,
}

/// 별 고치기 양식. 별 판(`?fix=1`)은 노트를 고르고(`n`), 항목 화면(`?stars=1`)은 붙은 별을 고른다(`s`).
/// 고른 것을 떼거나(`do=remove`), 옮길 별(`to`)로 옮긴다(`do=move`). 한 번이 묶음 하나라 알림에서 되돌린다.
#[derive(Clone, Debug)]
pub struct FixForm {
    /// `board`, `item`.
    pub code: &'static str,
    pub act: Act,
    pub picks_title: &'static str,
    pub picks_note: Option<&'static str>,
    pub picks_empty: &'static str,
    pub picks: Vec<Pick>,
    /// 다음 쪽 주소(별 판 노트가 한 쪽을 넘을 때).
    pub next: Option<String>,
    pub to: Vec<StarGroup>,
    /// 고른 옮길 별(거절된 뒤 다시 열 때).
    pub to_on: Option<String>,
    /// 여기서 떼지 못하는 것의 풀이(프로젝트로 붙은 별).
    pub hint: Option<String>,
    pub cancel: String,
}

/// 별 이름 바꾸기 양식(`/about/<별>?rename=1`).
#[derive(Clone, Debug)]
pub struct RenameForm {
    pub act: Act,
    pub name: String,
    pub cancel: String,
}

/// 별 합치기 양식(`/about/<별>?merge=1`). 합칠 별을 고르면(GET `into=`) 같은 화면에 미리 보기가 붙는다.
#[derive(Clone, Debug)]
pub struct MergeForm {
    /// 고르기가 가는 곳(이 별 판). 고르기는 쓰지 않는 GET 양식이다.
    pub base: String,
    pub to: Vec<StarGroup>,
    pub to_on: Option<String>,
    /// 고르기 칸 아래 풀이.
    pub hint: Option<&'static str>,
    pub plan: Option<MergePlan>,
    pub cancel: String,
}

/// 합치기 미리 보기(API `GET /stars/merge`). 옮겨 갈 노트와 따라갈 아래 별, 거절 까닭.
#[derive(Clone, Debug)]
pub struct MergePlan {
    /// 합칠 별(이름, 판 주소).
    pub into: (String, String),
    /// 한 줄 요약.
    pub ask: String,
    /// 옮길 것의 수.
    pub counts: Vec<String>,
    /// 풀이(아래 별, 두 별에 다 있는 노트, 고정, 되돌리기, 노션).
    pub notes: Vec<String>,
    /// 합치지 못하는 까닭(코드, 글). 있으면 합치기 단추가 없다.
    pub refuse: Option<(&'static str, String)>,
    /// 반대로 합치기(합칠 별의 판에서 이 별을 고른 미리 보기).
    pub reverse: Option<String>,
    /// 따라갈 아래 별(그 별의 노트 수).
    pub subs: Vec<Chip>,
    /// 옮길 노트(새것부터 한 쪽).
    pub rows: Vec<Row>,
    /// 한 쪽에 싣지 않은 노트 수.
    pub more: usize,
    /// 합치기(거절이면 없다).
    pub act: Option<Act>,
}

/// 별자리 화면의 배치. 넓은 화면(1200 이상)에서 왼쪽은 지도, 오른쪽은 판이다. 별 판은 지도를 곁에서 늦게 읽는다(그 폭 밖에서는 읽지 않는다).
#[derive(Clone, Debug)]
pub struct StarsPage {
    /// 곁 지도 조각 주소. 지도 화면은 본문에 지도가 있어 없다.
    pub side: Option<String>,
}

/// 잠금·오류·오프라인(화면 31)의 갈래. 큰 표지와 제목, 갈 곳이 갈래마다 다르다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailKind {
    /// 이 기기에서는 보기만(사람 기기 목록 밖, 맥 안 문).
    Lock,
    /// 문 앞 검사(주소, 출처, 토큰, 사람만·봇만).
    Gate,
    /// 없는 화면이나 항목.
    Missing,
    /// API 에 닿지 않거나 늦거나 답을 못 읽음. 다시 열어 보면 나을 수 있다.
    Down,
    Other,
}

impl FailKind {
    pub fn of(code: &str) -> FailKind {
        match code {
            "device_read_only" | "local_read_only" => FailKind::Lock,
            "bad_host"
            | "bad_origin"
            | "proxied_local"
            | "not_served"
            | "bad_token"
            | "token_scope"
            | "human_only"
            | "bot_only"
            | "bot_no_seat"
            | "seat_approve_device" => FailKind::Gate,
            "not_found" => FailKind::Missing,
            "api_down" | "api_timeout" | "api_broken" => FailKind::Down,
            _ => FailKind::Other,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            FailKind::Lock => "lock",
            FailKind::Gate => "gate",
            FailKind::Missing => "missing",
            FailKind::Down => "down",
            FailKind::Other => "other",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            FailKind::Lock => words::FAIL_LOCK,
            FailKind::Gate => words::FAIL_TITLE,
            FailKind::Missing => words::FAIL_MISSING,
            FailKind::Down => words::FAIL_DOWN,
            FailKind::Other => words::FAIL_OTHER,
        }
    }
}

/// 거절 페이지에서 갈 곳.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Retry,
    Seat,
    NewItem,
    Now,
    Find,
    Old,
}

impl Go {
    pub fn code(self) -> &'static str {
        match self {
            Go::Retry => "retry",
            Go::Seat => "seat",
            Go::NewItem => "new_item",
            Go::Now => "now",
            Go::Find => "find",
            Go::Old => "old",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Go::Retry => words::GO_RETRY,
            Go::Seat => words::SEAT_LINK,
            Go::NewItem => words::GO_NEW_ITEM,
            Go::Now => words::GO_NOW,
            Go::Find => words::GO_FIND,
            Go::Old => words::ITEM_OPEN_OLD,
        }
    }
}

/// 잠금·오류·오프라인(화면 31). 거절 페이지 하나에 하나만 놓인다.
#[derive(Clone, Debug)]
pub struct FailView {
    pub kind: FailKind,
    /// 영문 까닭 코드(.json 의 error 와 같은 것).
    pub code: &'static str,
    pub text: String,
    /// 갈 곳(첫째가 주 단추).
    pub go: Vec<(Go, String)>,
    /// 몇 초 뒤 다시 열어 보는가(API 에 닿지 않은 화면 읽기만).
    pub retry: Option<u32>,
    /// 받지 못한 쓰기의 친 글. 그 화면을 다시 그리지 못했을 때(API 가 꺼짐 등) 친 글을 잃지 않게 같은 곳으로 다시 보내는 양식을 둔다.
    pub kept: Option<Kept>,
}

/// 받지 못한 쓰기의 친 글(거절 페이지의 다시 보내기 양식, 공용 부품). 칸은 보낸 차례대로이고, 보이는 이름이 없는 칸은 숨은 칸이다.
#[derive(Clone, Debug)]
pub struct Kept {
    /// 다시 보낼 곳(POST).
    pub action: String,
    pub fields: Vec<KeptField>,
}

#[derive(Clone, Debug)]
pub struct KeptField {
    pub name: String,
    pub value: String,
    /// 보이는 이름. 없으면 숨은 칸.
    pub label: Option<&'static str>,
    /// 여러 줄 칸(본문).
    pub long: bool,
}

impl Kept {
    /// 받은 칸 그대로. `shown` 에 든 칸(이름, 보이는 이름, 여러 줄)만 보이고 나머지는 숨은 칸이다. 빈 보이는 칸도 남긴다.
    pub fn of(action: String, form: &[(String, String)], shown: &[(&str, &'static str, bool)]) -> Kept {
        let fields = form
            .iter()
            .map(|(name, value)| {
                let look = shown.iter().find(|(n, _, _)| n == name);
                KeptField {
                    name: name.clone(),
                    value: if look.is_some_and(|l| l.2) { value.replace("\r\n", "\n") } else { value.clone() },
                    label: look.map(|l| l.1),
                    long: look.is_some_and(|l| l.2),
                }
            })
            .collect();
        Kept { action, fields }
    }
}

impl FailView {
    /// 갈 곳을 하나 더한다. 같은 갈 곳은 한 번만.
    pub fn add(&mut self, go: Go, href: String, first: bool) {
        if self.go.iter().any(|(g, _)| *g == go) {
            return;
        }
        if first {
            self.go.insert(0, (go, href));
        } else {
            self.go.push((go, href));
        }
    }
}

/// 항목 하나(`/items/{id}`). 노트는 본문을 마크다운에서 그린 것으로 보이고, 고칠 수 있으면 「고치기」로 글자 칸을 연다.
#[derive(Clone, Debug)]
pub struct ItemView {
    pub id: String,
    pub kind: Kind,
    /// 틀 이름(식단, 기억). 없으면 비운다.
    pub type_name: Option<String>,
    pub title: String,
    pub status: String,
    pub version: String,
    pub who: Option<Who>,
    /// 둘째 줄(날짜, 시각, 태그, 영역). ` | ` 로 잇는다.
    pub meta: Vec<String>,
    /// 본문 원문. 다섯 쪽까지는 이어 붙인 전부, 더 길면 보는 쪽(`turn`)이다.
    pub body: String,
    /// 본문을 그린 HTML(`engram-mdhtml`). 이미 이스케이프한 것이다.
    pub body_html: String,
    /// 틀의 칸(이름, 값). 글자 값만.
    pub fields: Vec<(String, String)>,
    /// 할 일·일정 자세히(날짜, 시각, 반복, 프로젝트, 담당, 사람·장소, 앞일·뒷일). 노트에는 없다.
    pub plan: Vec<PlanLine>,
    /// 본문이 길어 이 화면에서 고칠 수 없다(옛 화면에서 고친다).
    pub long: bool,
    /// 긴 본문의 쪽 넘기기. 이어 붙여 한 화면에 보이면 없다.
    pub turn: Option<Turn>,
    /// 읽는 사이 본문이 바뀌어 쪽을 맞추지 못했다(다시 열면 맞는다).
    pub seam_fail: bool,
    /// 옛 화면에서 이 항목.
    pub old_href: Option<String>,
    /// 고치기. 쓸 수 없는 사람에게는 없다.
    pub edit: Option<Edit>,
    /// 이 항목에 열린 봇 제안(여백). 데스크톱은 본문 오른쪽, 그 밖은 본문 아래.
    pub margin: Vec<Row>,
    /// 이 항목이 붙은 별(이름, 별 판 주소).
    pub stars: Vec<(String, String)>,
    /// 별 고치기 양식을 여는 주소(`?stars=1`). 쓸 수 있는 사람에게, 영역 연결로 붙은 별이 있을 때만.
    pub stars_fix: Option<String>,
    /// 연 별 고치기 양식. 열려 있으면 본문 자리에 그린다(폰에서 본문 아래로 내려가지 않게).
    pub stars_form: Option<Box<FixForm>>,
    /// 리베레토 칸(노트만, 연결이 켜졌을 때).
    pub send: Option<SendSide>,
    /// 상태 동작(할 일: 끝내기, 그만두기, 다시 열기. 노트, 기록, 일정: 휴지통으로, 되살리기). 쓸 수 있는 사람에게만.
    pub acts: Vec<Act>,
    /// 연 잇기 양식(`?link=before|with`). 열려 있으면 본문 자리에 그린다.
    pub link_form: Option<Box<LinkForm>>,
    /// 반복 일정을 연 회차(`?on=`). 알림이 주소의 물음 칸을 지울 때도 남긴다.
    pub occ: Option<String>,
    /// 버전 관리(`/items/N/versions`). 노트와 작업일지에만.
    pub versions: Option<String>,
    /// 파일 올리기: 여는 주소(`?up=1`)와 연 양식. 쓸 수 있는 사람에게, 본문을 고칠 수 있는 노트와 작업일지에만.
    pub upload: Option<Upload>,
}

/// 항목 화면의 파일 올리기(스크립트 없이 된다). 올린 파일은 본문 끝에 링크 글로 넣는다.
#[derive(Clone, Debug)]
pub struct Upload {
    /// 양식을 여는 주소(`?up=1`).
    pub href: String,
    /// 연 양식의 동작(`item_file`, 읽은 판 `v`). 닫혀 있으면 없다.
    pub form: Option<Act>,
    /// 그만두고 돌아갈 곳.
    pub back: String,
}

/// 앞일, 함께하는 사람과 장소를 잇는 양식(공용 부품). 위는 찾는 칸(GET, 이 항목 화면), 아래는 고를 줄이고 줄마다 잇기 단추가 있다.
#[derive(Clone, Debug)]
pub struct LinkForm {
    /// `before`(앞일), `with`(사람과 장소).
    pub code: &'static str,
    pub title: &'static str,
    pub note: Option<&'static str>,
    /// 찾는 칸이 보낼 곳(이 항목 화면)과 친 낱말.
    pub find: String,
    pub q: String,
    /// 고를 줄(`link_add` 단추).
    pub rows: Vec<Row>,
    /// 보이지 않은 줄 수(찾는 낱말로 좁힌다).
    pub more: usize,
    pub empty: &'static str,
    pub cancel: String,
}

/// 긴 본문(다섯 쪽 넘게)의 쪽 넘기기. 쪽 주소는 `?part=N` 이다.
#[derive(Clone, Debug)]
pub struct Turn {
    /// 지금 쪽과 쪽 수.
    pub page: u32,
    pub pages: u32,
    /// 이 항목 화면 주소(`/items/7`). 쪽은 뒤에 붙인다.
    pub base: String,
}

impl Turn {
    /// 쪽 n 의 주소. `ext` 는 `.md`·`.json` 이나 빈 글이다. 첫 쪽은 쪽 표시 없이 항목 주소다.
    pub fn href(&self, n: u32, ext: &str) -> String {
        if n <= 1 { format!("{}{ext}", self.base) } else { format!("{}{ext}?part={n}", self.base) }
    }

    pub fn prev(&self) -> Option<u32> {
        (self.page > 1).then(|| self.page - 1)
    }

    pub fn next(&self) -> Option<u32> {
        (self.page < self.pages).then(|| self.page + 1)
    }
}

/// 제안 하나(`/proposals/{id}`, 화면 11). 묻는 것, 누가 언제, 까닭, 바뀔 값, 고르기.
#[derive(Clone, Debug)]
pub struct ProposalView {
    pub id: String,
    /// `memory`, `tags`, `text`, `change`.
    pub kind: String,
    pub ask: &'static str,
    pub who: Option<Who>,
    pub time: Option<String>,
    pub why: Option<String>,
    /// `open`, `accepted`, `rejected`.
    pub status: String,
    /// 지금 고를 수 있다(열려 있고 대상이 살아 있다).
    pub live: bool,
    /// 나중에로 미뤄 두었다(내일 아침까지 지금 선에 안 보인다).
    pub later: bool,
    /// 받아들일 수 없는 까닭(본문 바꾸기의 찾는 글이 사라짐 `text_moved`).
    pub warn: Option<&'static str>,
    pub item: Target,
    pub change: Change,
    /// 받아들이기(읽은 판 `v`), 나중에, 그대로 두기. 고를 수 없으면 비었다.
    pub acts: Vec<Act>,
    /// 「고쳐서」 양식. 쓸 수 없는 사람과 끝난 제안에는 없다.
    pub fix: Option<Fix>,
}

/// 제안의 대상 항목.
#[derive(Clone, Debug)]
pub struct Target {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub version: String,
    pub href: String,
}

/// 바뀔 값. 종류마다 보이는 모양이 다르다.
#[derive(Clone, Debug)]
pub enum Change {
    /// 기억은 그 노트가 곧 제안이다. 받아들이면 확인필요를 뗀다.
    Memory {
        title: String,
        body: String,
    },
    Tags {
        add: Vec<String>,
        remove: Vec<String>,
    },
    /// 본문 한 곳. 앞뒤 글은 찾는 글 둘레의 몇 줄이다.
    Text {
        before: String,
        find: String,
        replace: String,
        after: String,
    },
    /// 칸(이름, 지금, 바뀐 뒤).
    Fields(Vec<(String, String, String)>),
    /// 별 나누기: 새 아래 별 이름, 옮길 노트 수와 새것 제목 몇 개.
    Split {
        name: String,
        count: usize,
        titles: Vec<String>,
    },
}

/// 「고쳐서」 양식. 받아들이기와 같은 길에 `c.<이름>` 칸을 더해 보낸다.
#[derive(Clone, Debug)]
pub struct Fix {
    pub act: Act,
    pub open: bool,
    pub fields: Vec<FixField>,
}

#[derive(Clone, Debug)]
pub struct FixField {
    /// 보낼 이름(`c.title`, `c.add`, `c.replace`, `c.props.<칸>`).
    pub name: String,
    pub label: String,
    pub value: String,
    /// 여러 줄 글자 칸.
    pub area: bool,
    /// 글자 수 한도.
    pub max: usize,
    pub hint: Option<&'static str>,
}

/// 고치는 양식. `open` 이면 글자 칸이 열려 있고, 아니면 「고치기」 단추만 보인다.
#[derive(Clone, Debug)]
pub struct Edit {
    pub act: Act,
    pub open: bool,
    pub title: String,
    /// 본문 칸. 고칠 수 없는 본문(긴 글, 봇과 노트)은 없다.
    pub body: Option<String>,
    /// 날짜 칸(할 일, 일정).
    pub day: Option<String>,
    /// 시작 시각 칸(일정).
    pub start: Option<String>,
    /// 틀의 칸(이름, 값).
    pub fields: Vec<(String, String)>,
    /// 본문을 고칠 수 없는 까닭 코드(긴 글 `body_long`, 봇 `bot_note_body`).
    pub body_off: Option<&'static str>,
    /// 끝 시각 칸(일정).
    pub end: Option<String>,
    /// 끝 날 칸(여러 날 일정).
    pub end_day: Option<String>,
    /// 반복 칸(할 일, 일정). `매주 월 수 | 10번` 같은 글.
    pub repeat: Option<String>,
    /// 프로젝트 칸(할 일, 일정). 이름으로 고른다.
    pub project: Option<String>,
    /// 태그 칸(모든 항목). 띄어쓰기나 쉼표로 나눈 글.
    pub tags: Option<String>,
    /// 본문 칸에 그림과 파일을 붙여 넣는 길(`file_add`). 쓸 수 있는 사람이 본문을 고칠 때만.
    pub up: Option<Act>,
}

/// 할 일·일정 자세히(화면 14)의 한 줄. 날짜, 시각, 반복, 프로젝트, 담당, 사람·장소, 앞일, 뒷일.
#[derive(Clone, Debug)]
pub struct PlanLine {
    /// `day`, `time`, `repeat`, `project`, `assignee`, `with`, `before`, `after`, `status`.
    pub key: &'static str,
    pub label: &'static str,
    /// 글로 보이는 값. 이어진 항목(앞일, 뒷일)만 있으면 비운다.
    pub value: String,
    /// 이어진 항목(앞일, 뒷일, 사람과 장소).
    pub links: Vec<PlanLink>,
    /// 더 잇는 양식을 여는 주소(`?link=before|with`). 쓸 수 있는 사람에게만.
    pub add: Option<String>,
    /// 이 줄의 동작(반복 일정 이 날: 이 날만 수정, 이 날만 제외). 쓸 수 있는 사람에게만.
    pub acts: Vec<Act>,
    /// 이 줄 안의 한 줄 넣기 칸(일정에 할 일 달기). 쓸 수 있는 사람에게만.
    pub put: Option<Put>,
}

impl PlanLine {
    pub fn new(key: &'static str, label: &'static str, value: String) -> PlanLine {
        PlanLine { key, label, value, links: Vec::new(), add: None, acts: Vec::new(), put: None }
    }
}

/// 자세히 칸 안의 한 줄 넣기 칸(공용 부품 `parts::add_line`).
#[derive(Clone, Debug)]
pub struct Put {
    pub act: Act,
    pub label: &'static str,
    pub placeholder: String,
    /// 한 번 쓰는 열쇠(HTML 에만, 아래 입력 칸과 따로). 봇은 보내지 않아도 된다.
    pub key: Option<String>,
}

/// 자세히 칸에 이어진 항목 하나.
#[derive(Clone, Debug)]
pub struct PlanLink {
    pub title: String,
    /// 그 항목 화면. 이 화면에 없는 것(사람, 장소)은 옛 화면 주소이거나 없다.
    pub href: Option<String>,
    /// 끝난 일(끝냄, 그만둠).
    pub done: bool,
    /// 떼기(`link_remove`). 쓸 수 있는 사람에게만.
    pub remove: Option<Act>,
}

/// 봇 하나의 지금 상태. v1 은 묶음과 제안으로만 안다(막힘, 응답 없음은 맡긴 일이 생기면 더한다).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotState {
    /// 10분 안에 쓴 묶음이 있다.
    Live,
    /// 이 봇이 남긴 열린 제안이 있다.
    Waiting,
    Resting,
}

impl BotState {
    pub fn code(self) -> &'static str {
        match self {
            BotState::Live => "live",
            BotState::Waiting => "waiting",
            BotState::Resting => "resting",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            BotState::Live => words::BOT_LIVE,
            BotState::Waiting => words::BOT_WAITING,
            BotState::Resting => words::BOT_RESTING,
        }
    }
}

/// 봇 화면의 카드 하나. 배지, 이름, 하는 일, 상태, 오늘 한 일, 최근 묶음(되돌리기), 지키는 규칙 한 줄.
#[derive(Clone, Debug)]
pub struct BotCard {
    pub actor: String,
    pub who: Who,
    pub role: Option<String>,
    pub state: BotState,
    /// 오늘 바꾼 수.
    pub today: usize,
    /// 마지막으로 쓴 때(`12:40`, `어제`).
    pub last: Option<String>,
    /// 묶음 줄(`Kind::Changes`). 줄마다 묶음 화면 주소와 되돌리기.
    pub sets: Vec<Row>,
    /// 보이지 않은 묶음 수.
    pub more: usize,
    /// 그 봇 하나만 보는 주소. 그 화면 안에서는 없다.
    pub href: Option<String>,
    /// 기다리는 제안 수.
    pub asks: usize,
    pub rule: &'static str,
}

/// 묶음 하나(`/sets/{id}`). 바뀐 항목과 연결, 되돌리지 않고 둔 칸.
#[derive(Clone, Debug)]
pub struct SetView {
    pub id: String,
    pub actor: String,
    pub who: Option<Who>,
    pub title: String,
    pub why: Option<String>,
    pub source: Option<String>,
    /// `오늘 03:12 - 03:40`
    pub when: String,
    /// 되돌림, 하는 중, 7일 지남 같은 한 줄. 되돌릴 수 있으면 없다.
    pub state: Option<String>,
    pub live: bool,
    pub reverted: bool,
    pub items: Vec<Row>,
    pub links: Vec<Row>,
    pub kept: Vec<Row>,
    pub acts: Vec<Act>,
    /// 그 봇 화면 주소.
    pub bot_href: String,
}

pub use crate::config::ModuleLine;
pub use crate::outer::{Link, ModTab};

/// 바깥 연결의 스위치(마이그레이션 118). 열려 있을 때만 그 연결의 토큰이 글을 읽어 간다.
#[derive(Clone, Debug)]
pub struct DoorView {
    pub open: bool,
    /// 마지막으로 바꾼 때(보이는 글). 한 번도 안 바꿨으면 없다.
    pub at: Option<String>,
    /// 지금 열면 갈 기억 수(론도 태그를 단 확정 기억).
    pub marked: Option<usize>,
    /// 살아 있는 연결 토큰 수. 0 이면 열어도 읽어 갈 쪽이 없다(연결 전).
    pub tokens: usize,
    /// 토큰이 끝나는 날(가장 늦은 것, 보이는 글).
    pub until: Option<String>,
    /// 마지막으로 읽어 간 때(보이는 글).
    pub last_read: Option<String>,
    /// 반대로 바꾸는 동작(`module`, 칸 `on`). 쓸 수 있는 사람에게만 그린다(막는 것은 서버다).
    pub act: Option<Act>,
    /// 보내는 연결(리베레토)의 상태. 론도처럼 바깥이 가지러 오는 연결은 없다.
    pub send: Option<SendState>,
    /// 론도 작업실에서 읽어 온 작업 목록의 머리(board.read.v1). 한 번도 묻지 않았거나 론도가 아니면 없다.
    pub board: Option<BoardHead>,
}

/// 론도 작업실에서 읽어 온 작업 목록의 머리(API `GET /rondo` 의 `reads`). 목록 자체는 「론도」 칸만 읽는다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoardHead {
    pub count: usize,
    /// 나를 기다리는 일 수.
    pub me: usize,
    /// 마지막으로 다 읽은 때(보이는 글).
    pub read_at: Option<String>,
    /// 마지막으로 물었다가 못 읽은 까닭 코드와 상태 코드(503 은 맥이 폴더를 막음). 다 읽었으면 없다.
    pub error: Option<String>,
    pub status: Option<u16>,
    /// 틀린 답이면 어긋난 칸(`jobs.3.title 80자까지`).
    pub detail: Option<String>,
    pub reading: bool,
}

/// 보내는 연결(엔그램이 밖으로 보냄, 리베레토)의 상태(API `GET /libretto`). 토큰 값은 오지 않는다(있는지만).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SendState {
    /// 받는 쪽 주소와 토큰 파일이 다 있어 보낼 수 있다.
    pub ready: bool,
    /// 받는 쪽 사이트(`https://example.com`). 설정에 없거나 틀리면 없다.
    pub site: Option<String>,
    pub token: bool,
    /// 받은 글 수.
    pub done: usize,
    /// 손볼 글 수(다시 보낼 차례, 꺼져 멈춤, 멈춤).
    pub fix: usize,
    /// 보내는 중인 수.
    pub sending: usize,
    /// 마지막으로 받은 때(보이는 글).
    pub last_done: Option<String>,
    /// 리베레토에서 읽어 온 글 목록의 머리(posts.read.v1). 한 번도 묻지 않았으면 없다.
    pub posts: Option<PostsHead>,
}

/// 읽어 온 글 목록의 머리(API `GET /libretto` 의 `reads`). 목록 자체는 리베레토 화면만 읽는다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostsHead {
    pub count: usize,
    /// 곁에 둔 새 글이 있는 글 수(리베레토에서 골라야 한다).
    pub held: usize,
    /// 마지막으로 다 읽은 때(보이는 글).
    pub read_at: Option<String>,
    /// 마지막으로 물었다가 못 읽은 까닭 코드. 다 읽었으면 없다.
    pub error: Option<String>,
    pub reading: bool,
}

/// 바깥 모듈 하나(`outer`). 「연결」 화면에서는 카드(스위치, 칸 줄, 그 화면 열기), 모듈 화면에서는 머리(연결 설정으로)다.
#[derive(Clone, Debug)]
pub struct LinkView {
    pub name: &'static str,
    pub title: &'static str,
    pub role: &'static str,
    pub icon: crate::icons::Icon,
    pub link: Link,
    /// 그 모듈 화면 주소.
    pub href: String,
    /// 스위치. 받는 문이 있고 설정에 있으며 상태를 읽었을 때만 있다.
    pub door: Option<DoorView>,
    /// 칸 줄(이름, 값). 무엇이 오가는지, 토큰, 마지막으로 읽은 때.
    pub fields: Vec<(&'static str, String)>,
    /// 지키는 규칙 한 줄.
    pub rule: &'static str,
    /// 모듈 화면의 머리면 참. 스위치 대신 「연결 설정」 링크를 단다.
    pub head: bool,
}

/// 넓은 화면(1200 이상)의 세 칸: 왼쪽 지금 선, 가운데 고른 것, 오른쪽 기다림과 봇. HTML 에만 그린다(.md·.json 은 이 페이지의 본문 그대로).
/// 지금 화면은 본문이 곧 지금 선이고 가운데에 맨 위 기다림을 연다. 항목·제안 화면은 본문이 가운데로 가고 지금 선을 곁에 싣는다.
/// 노트 화면은 왼쪽 칸이 지금 선 대신 그 노트를 연 노트 목록이다(`views::note_list::side`).
#[derive(Clone, Debug, Default)]
pub struct Tri {
    /// 곁에 싣는 칸들(항목·제안 화면). 왼쪽 칸(지금 선, 노트는 노트 목록)과 오른쪽 칸(기다림과 봇, `now::side`)이다. 지금 화면은 비운다.
    pub line: Vec<Block>,
    /// 가운데 칸(지금 화면). 항목·제안 화면은 비운다(본문이 가운데다).
    pub detail: Vec<Block>,
    /// 가운데 칸 머리의 이름.
    pub label: &'static str,
    /// 가운데 칸 머리의 닫기(왼쪽 칸 화면으로 돌아간다: 지금, 노트는 그 목록). 없으면 닫기가 없다.
    pub close: Option<Close>,
    /// 노트 본문을 고치는 중이면 가운데 칸이 오른쪽 칸(기다림과 봇)까지 쓴다. 읽을 때는 세 칸 그대로다.
    pub wide_edit: bool,
    /// 두 칸(목록 | 내용)이면 그 모양. 오른쪽 칸(기다림과 봇) 없이 왼쪽 목록과 내용만 그린다. 없으면 세 칸이다.
    pub pair: Option<Pair>,
}

/// 넓은 화면(1200 이상)의 두 칸 모양. 목록 화면은 왼쪽이 그 목록이고 오른쪽에 고른 것(안 고르면 맨 위)을 열고,
/// 항목 화면은 왼쪽에 그 항목을 연 목록을 싣는다. 1200 아래는 지금처럼 한 칸이다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
    /// 내용 넓게: 목록 400 | 내용(노트).
    Detail,
    /// 목록 넓게: 목록 880 까지 | 내용 440 이상(할 일, 인박스). 목록 줄은 한 줄로 낮게 그린다.
    List,
}

impl Tri {
    /// 곁에 싣는 칸이 있는 쪽(항목·제안 화면).
    pub fn hosts(&self) -> bool {
        !self.line.is_empty()
    }
}

/// 가운데 칸 머리의 닫기.
#[derive(Clone, Debug)]
pub struct Close {
    pub href: String,
    pub label: &'static str,
    pub icon: crate::icons::Icon,
}

/// 위 막대의 탭. 「연결」은 위 막대 오른쪽 링크이고, 켜진 바깥 모듈은 그 이름으로 칸이 생긴다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Now,
    /// 일정(`/events`).
    Events,
    /// 노트 목록(`/notes`)과 노트 손보기(새 노트, 태그).
    Notes,
    Stars,
    Bots,
    Links,
    /// 옛 화면에서 여는 것(`/old`). 위 막대의 「옛 화면」.
    Old,
    Module(&'static str),
}

#[derive(Clone, Debug)]
pub struct Doc {
    /// 끝말 없는 주소(`/now`, `/items/7`). `None` 이면 .md·.json 짝이 없는 페이지(거절, 없는 주소)다.
    pub path: Option<String>,
    pub title: String,
    pub tab: Option<Tab>,
    /// 1200 위 세 칸(왼쪽 지금 선)에서 켜 보이는 탭. 항목 화면은 「지금」이고 1200 아래는 `tab`(노트, 일정)이다.
    /// 세 칸을 붙일 때만 단다. `aria-current` 는 언제나 `tab` 에 있다.
    pub tab_wide: Option<Tab>,
    pub blocks: Vec<Block>,
    /// 거절·실패 페이지의 까닭 코드.
    pub error: Option<&'static str>,
    pub status: u16,
    /// htmx 가 이 간격(초)마다 다시 읽는다.
    pub poll: Option<u16>,
    pub you: You,
    /// 입력 칸의 한 번 쓰는 열쇠(같은 글을 두 번 보내도 한 번만 들어간다). 입력 칸이 없는 페이지는 없다.
    pub capture_key: Option<String>,
    /// 입력 칸이 그 프로젝트에 넣는다(프로젝트 화면). 프로젝트 번호다.
    pub capture_project: Option<String>,
    /// 입력 칸이 넣는 할 일을 그 사람(장소)과 잇는다(사람 화면). 번호와 칸 안내 글이다.
    pub capture_with: Option<(String, &'static str)>,
    pub toast: Option<Toast>,
    /// 데스크톱에서 본문 옆에 여백 칸이 있는 페이지(항목과 봇 제안).
    pub wide: bool,
    /// 넓은 화면의 세 칸(지금, 항목, 제안). 있으면 `wide` 대신 이것으로 그린다.
    pub tri: Option<Tri>,
    /// 넓은 화면에서 카드를 여러 줄로 늘어놓는 페이지(봇 목록).
    pub cards: bool,
    /// 별자리 화면(지도, 별 판).
    pub stars: Option<StarsPage>,
    /// 메뉴의 바깥 모듈 칸(HTML 에만 그린다). `None` 이면 아직 읽지 않은 것이고 화면을 그리기 전에 읽는다.
    pub mods: Option<Vec<ModTab>>,
    /// 장애 띠 줄(`band`, HTML 에만 그린다). 차례는 띠에 보일 차례다. 비면 띠가 없다.
    pub band: Vec<String>,
}

impl Doc {
    pub fn page(path: impl Into<String>, title: impl Into<String>, tab: Tab, you: You) -> Doc {
        Doc {
            path: Some(path.into()),
            title: title.into(),
            tab: Some(tab),
            tab_wide: None,
            blocks: Vec::new(),
            error: None,
            status: 200,
            poll: None,
            you,
            capture_key: None,
            capture_project: None,
            capture_with: None,
            toast: None,
            wide: false,
            tri: None,
            cards: false,
            stars: None,
            mods: None,
            band: Vec::new(),
        }
    }

    /// 거절 페이지(화면 31). `old` 는 옛 화면 주소(그곳에서 하라고 할 때). 갈래마다 기본으로 갈 곳을 둔다.
    pub fn fail(status: u16, code: &'static str, old: Option<(String, String)>) -> Doc {
        let kind = FailKind::of(code);
        let mut f = FailView { kind, code, text: words::reason(code).to_owned(), go: Vec::new(), retry: None, kept: None };
        if let Some((_, href)) = old {
            f.add(Go::Old, href, false);
        }
        // 문 앞 검사에 걸린 것은 이 화면 안 어디로 가도 같다
        if kind != FailKind::Gate {
            f.add(Go::Now, crate::views::now::PATH.to_owned(), false);
        }
        if kind == FailKind::Missing {
            f.add(Go::Find, crate::views::find::PATH.to_owned(), false);
        }
        Doc {
            path: None,
            title: kind.title().to_owned(),
            tab: None,
            tab_wide: None,
            blocks: vec![Block::Fail(f)],
            error: Some(code),
            status,
            poll: None,
            you: You::nobody(),
            capture_key: None,
            capture_project: None,
            capture_with: None,
            toast: None,
            wide: false,
            tri: None,
            cards: false,
            stars: None,
            mods: None,
            band: Vec::new(),
        }
    }

    /// 거절 페이지의 칸(화면 31). 거절 페이지가 아니면 없다.
    /// 쓰기가 API 에 닿지 못했을 때(꺼짐, 늦음, 깨진 답)의 거절 페이지. 친 칸을 「다시 저장」 양식(`to` 로 POST)으로 남긴다.
    /// `shown` 은 보이는 칸(이름, 보이는 이름, 여러 줄)이고 나머지는 숨은 칸이다. API 가 받고 거절한 것이면 없다(화면으로 돌아간다).
    pub fn kept(
        status: u16,
        code: &'static str,
        to: String,
        form: &[(String, String)],
        shown: &[(&str, &'static str, bool)],
    ) -> Option<Doc> {
        if !matches!(code, "api_down" | "api_timeout" | "api_broken") {
            return None;
        }
        let mut d = Doc::fail(status, code, None);
        if let Some(f) = d.fail_mut() {
            f.kept = Some(Kept::of(to, form, shown));
        }
        Some(d)
    }

    pub fn fail_mut(&mut self) -> Option<&mut FailView> {
        self.blocks.iter_mut().find_map(|b| if let Block::Fail(f) = b { Some(f) } else { None })
    }

    /// 다시 열어 볼 초(API 에 닿지 않은 화면).
    pub fn retry(&self) -> Option<u32> {
        self.blocks.iter().find_map(|b| if let Block::Fail(f) = b { f.retry } else { None })
    }

    pub fn sections(&self) -> impl Iterator<Item = &Section> {
        self.blocks.iter().filter_map(|b| if let Block::Section(s) = b { Some(s) } else { None })
    }

    /// 이 페이지의 줄 전부(구역과 일정 목록). 쓰고 돌아온 알림이 제목을 찾는다.
    pub fn all_rows(&self) -> Vec<&Row> {
        let mut out: Vec<&Row> = self.sections().flat_map(Section::rows).collect();
        for b in &self.blocks {
            match b {
                Block::Cal(v) => out.extend(v.rows()),
                Block::Project(v) => out.extend(v.rows()),
                Block::Person(v) => out.extend(v.rows()),
                _ => {}
            }
        }
        out
    }

    /// 이 페이지에 나온 동작 이름(겹치지 않게, 나온 차례).
    pub fn used_actions(&self) -> Vec<&'static Action> {
        let mut out: Vec<&'static Action> = Vec::new();
        let mut add = |a: &'static Action| {
            if !out.iter().any(|x| x.name == a.name) {
                out.push(a);
            }
        };
        for b in &self.blocks {
            match b {
                Block::Item(it) => {
                    if let Some(e) = &it.edit {
                        add(e.act.action);
                    }
                    it.margin.iter().flat_map(|r| &r.acts).for_each(|a| add(a.action));
                    if let Some(f) = &it.stars_form {
                        add(f.act.action);
                    }
                    it.acts.iter().for_each(|a| add(a.action));
                    it.plan.iter().flat_map(|p| &p.links).flat_map(|l| &l.remove).for_each(|a| add(a.action));
                    it.plan.iter().flat_map(|p| p.acts.iter().chain(p.put.iter().map(|x| &x.act))).for_each(|a| add(a.action));
                    it.link_form.iter().flat_map(|f| &f.rows).flat_map(|r| &r.acts).for_each(|a| add(a.action));
                    it.edit.iter().flat_map(|e| &e.up).chain(it.upload.iter().flat_map(|u| &u.form)).for_each(|a| add(a.action));
                }
                Block::Proposal(p) => p.acts.iter().for_each(|a| add(a.action)),
                Block::Bot(b) => b.sets.iter().flat_map(|r| &r.acts).for_each(|a| add(a.action)),
                Block::Set(v) => v.acts.iter().for_each(|a| add(a.action)),
                Block::Module(m) => m.door.iter().flat_map(|d| &d.act).for_each(|a| add(a.action)),
                Block::Star(h) => h.split.iter().flat_map(|c| &c.acts).for_each(|a| add(a.action)),
                Block::Split(f) => add(f.act.action),
                Block::Fix(f) => add(f.act.action),
                Block::Rename(f) => add(f.act.action),
                Block::Merge(f) => f.plan.iter().flat_map(|p| &p.act).for_each(|a| add(a.action)),
                Block::Send(v) => v.acts.iter().for_each(|a| add(a.action)),
                Block::Notes(v) => v.acts().into_iter().for_each(|a| add(a.action)),
                Block::Ledger(v) => crate::ledger::acts(v).into_iter().for_each(|a| add(a.action)),
                Block::Memory(v) => v.acts().into_iter().for_each(|a| add(a.action)),
                Block::Cal(v) => v.acts().into_iter().for_each(|a| add(a.action)),
                Block::Meals(v) => v.add.iter().for_each(|a| add(a.action)),
                Block::Ms(v) => v.acts().into_iter().for_each(|a| add(a.action)),
                Block::Types(v) => v.acts().into_iter().for_each(|a| add(a.action)),
                Block::Routines(v) => v.acts().into_iter().for_each(|a| add(a.action)),
                Block::NoteImport(v) => v.acts().into_iter().for_each(|a| add(a.action)),
                Block::Projects(v) => v.acts().into_iter().for_each(|a| add(a.action)),
                Block::Project(v) => v.acts().into_iter().for_each(|a| add(a.action)),
                Block::People(v) => v.acts().into_iter().for_each(|a| add(a.action)),
                Block::Person(v) => v.acts().into_iter().for_each(|a| add(a.action)),
                _ => {}
            }
        }
        for r in self.sections().flat_map(Section::rows) {
            r.acts.iter().for_each(|a| add(a.action));
        }
        out
    }
}

pub fn who_words(w: ActWho) -> &'static str {
    match w {
        ActWho::Human => words::WHO_HUMAN,
        ActWho::Both => words::WHO_BOTH,
        ActWho::Bot => words::WHO_BOT,
    }
}

pub fn limit_words(l: BotLimit) -> Option<&'static str> {
    match l {
        BotLimit::None => None,
        BotLimit::NoNoteBody => Some(words::LIMIT_NO_NOTE_BODY),
        BotLimit::SuggestOnly => Some(words::LIMIT_SUGGEST_ONLY),
        BotLimit::OwnOnly => Some(words::LIMIT_OWN_ONLY),
    }
}

fn opt(v: Option<&str>) -> Value {
    v.map_or(Value::Null, Value::str)
}

pub fn action_json(a: &Action) -> Value {
    Value::dict([
        ("name", Value::str(a.name)),
        ("method", Value::str(a.method.as_str())),
        ("path", Value::str(a.path)),
        ("label", Value::str(a.label)),
        ("who", Value::List(a.who.names().iter().map(|n| Value::str(*n)).collect())),
        ("bot_limit", opt(a.limit.code())),
        ("ready", Value::Bool(a.ready)),
    ])
}

pub(crate) fn row_json(r: &Row) -> Value {
    let acts = r.acts.iter().map(act_json).collect();
    Value::dict([
        ("role", Value::str(role::ROW)),
        ("id", opt(r.id.as_deref())),
        ("kind", Value::str(r.kind.code())),
        ("title", Value::str(&r.title)),
        ("time", opt(r.time.as_deref())),
        ("who", r.who.as_ref().map_or(Value::Null, Who::json)),
        ("meta", Value::List(r.meta.iter().map(Value::str).collect())),
        ("body", opt(r.body.as_deref())),
        ("done", Value::Bool(r.done)),
        ("flagged", Value::Bool(r.flagged)),
        ("href", opt(r.href.as_deref())),
        ("away", Value::Bool(r.away)),
        ("actions", Value::List(acts)),
    ])
}

fn act_json(a: &Act) -> Value {
    Value::dict([
        ("name", Value::str(a.action.name)),
        ("label", Value::str(a.label())),
        ("method", Value::str(a.action.method.as_str())),
        ("path", Value::str(&a.path)),
        ("who", Value::List(a.action.who.names().iter().map(|n| Value::str(*n)).collect())),
        ("ready", Value::Bool(a.action.ready)),
        ("fields", act_fields_json(&a.fields)),
    ])
}

/// 보낼 칸. 같은 이름이 여럿이면(묶음의 거래들) 목록으로 싣는다.
fn act_fields_json(fields: &[(&'static str, String)]) -> Value {
    let mut out: indexmap::IndexMap<String, Value> = indexmap::IndexMap::new();
    for (k, v) in fields {
        match out.get_mut(*k) {
            Some(Value::List(l)) => l.push(Value::str(v)),
            Some(one) => *one = Value::List(vec![one.clone(), Value::str(v)]),
            None => {
                out.insert((*k).to_owned(), Value::str(v));
            }
        }
    }
    Value::Dict(out)
}

fn pairs_json(p: &[(String, String)]) -> Value {
    Value::Dict(p.iter().map(|(k, v)| (k.clone(), Value::str(v))).collect())
}

fn item_json(it: &ItemView) -> Value {
    // 봇이 보낼 칸: 판(v)은 늘, 제목, 고칠 수 있으면 본문, 날짜·시각, 틀 칸은 `f.<이름>`
    let edit = it.edit.as_ref().map_or(Value::Null, |e| {
        let send = Value::List(edit_send(e).iter().map(Value::str).collect());
        let mut a = act_json(&e.act);
        if let Value::Dict(m) = &mut a {
            m.insert("send".into(), send);
            m.insert("body_off".into(), opt(e.body_off));
        }
        a
    });
    Value::dict([
        ("role", Value::str(role::ITEM)),
        ("id", Value::str(&it.id)),
        ("kind", Value::str(it.kind.code())),
        ("type", opt(it.type_name.as_deref())),
        ("title", Value::str(&it.title)),
        ("status", Value::str(&it.status)),
        ("version", Value::str(&it.version)),
        ("who", it.who.as_ref().map_or(Value::Null, Who::json)),
        ("meta", Value::List(it.meta.iter().map(Value::str).collect())),
        ("fields", pairs_json(&it.fields)),
        ("plan", Value::List(it.plan.iter().map(plan_json).collect())),
        ("body", Value::str(&it.body)),
        ("long", Value::Bool(it.long)),
        ("page", it.turn.as_ref().map_or(Value::Null, turn_json)),
        ("seam_fail", Value::Bool(it.seam_fail)),
        ("old_href", opt(it.old_href.as_deref())),
        ("edit", edit),
        ("proposals", Value::List(it.margin.iter().map(row_json).collect())),
        ("stars", Value::List(it.stars.iter().map(|(n, h)| Value::dict([("name", Value::str(n)), ("href", Value::str(h))])).collect())),
        ("stars_fix", opt(it.stars_fix.as_deref())),
        ("stars_form", it.stars_form.as_deref().map_or(Value::Null, fix_json)),
        ("libretto", it.send.as_ref().map_or(Value::Null, side_json)),
        ("actions", Value::List(it.acts.iter().map(act_json).collect())),
        ("link_form", it.link_form.as_deref().map_or(Value::Null, link_form_json)),
        ("versions", opt(it.versions.as_deref())),
        ("upload", it.upload.as_ref().map_or(Value::Null, |u| u.form.as_ref().map_or_else(|| Value::str(&u.href), act_json))),
    ])
}

/// 잇기 양식: 찾는 곳(GET `find?link=<code>&q=`), 고를 줄(줄마다 `link_add`), 남은 수.
fn link_form_json(f: &LinkForm) -> Value {
    Value::dict([
        ("role", Value::str(role::LINK_FORM)),
        ("code", Value::str(f.code)),
        ("title", Value::str(f.title)),
        ("find", Value::str(format!("{}?link={}&q=", f.find, f.code))),
        ("q", Value::str(&f.q)),
        ("rows", Value::List(f.rows.iter().map(row_json).collect())),
        ("more", Value::int(f.more as i128)),
        ("empty", Value::str(f.empty)),
        ("cancel", Value::str(&f.cancel)),
    ])
}

fn link_form_md(f: &LinkForm) -> String {
    let mut out = format!("### {}\n\n", f.title);
    if let Some(n) = f.note {
        out.push_str(&format!("{n}\n\n"));
    }
    out.push_str(&format!("- {}: `GET {}?link={}&q=`\n\n", words::LINK_FIND, f.find, f.code));
    if f.rows.is_empty() {
        out.push_str(&format!("{}\n\n", f.empty));
    } else {
        for r in &f.rows {
            row_md(&mut out, r);
        }
        out.push('\n');
    }
    if f.more > 0 {
        out.push_str(&format!("{}\n\n", words::more(f.more)));
    }
    out.push_str(&format!("[{}]({})\n\n", words::LINK_CLOSE, f.cancel));
    out
}

/// 긴 본문의 쪽(지금 쪽, 쪽 수, 앞·뒤 쪽 주소).
fn turn_json(t: &Turn) -> Value {
    let at = |n: Option<u32>| n.map_or(Value::Null, |n| Value::str(t.href(n, "")));
    Value::dict([
        ("role", Value::str(role::TURN)),
        ("page", Value::int(t.page.into())),
        ("pages", Value::int(t.pages.into())),
        ("prev", at(t.prev())),
        ("next", at(t.next())),
    ])
}

/// 노트 화면의 리베레토 칸.
fn side_json(s: &SendSide) -> Value {
    Value::dict([
        ("state", Value::str(s.code)),
        ("text", opt(s.line.as_deref())),
        ("warn", Value::Bool(s.warn)),
        ("go", s.go.as_ref().map_or(Value::Null, |(t, h)| Value::dict([("text", Value::str(*t)), ("href", Value::str(h))]))),
        ("open", opt(s.open.as_deref())),
    ])
}

fn fields_json(f: &[(&'static str, String)]) -> Value {
    Value::List(f.iter().map(|(k, v)| Value::dict([("name", Value::str(*k)), ("value", Value::str(v))])).collect())
}

fn notice_json(n: &Notice) -> Value {
    Value::dict([
        ("role", Value::str(role::NOTICE)),
        ("level", Value::str(if n.level == Level::Warn { "warn" } else { "info" })),
        ("code", Value::str(n.code)),
        ("text", Value::str(&n.text)),
    ])
}

/// 리베레토로 보낼 글. 본문은 받는 쪽에 가는 그대로다.
fn send_json(v: &SendView) -> Value {
    Value::dict([
        ("role", Value::str(role::SEND)),
        ("code", Value::str(v.code)),
        ("id", opt(v.id.as_deref())),
        ("state", opt(v.state.as_deref())),
        (
            "note",
            v.note.as_ref().map_or(Value::Null, |(id, t)| {
                Value::dict([
                    ("id", Value::str(id)),
                    ("title", Value::str(t)),
                    ("href", Value::str(format!("{}{id}", crate::views::item::PREFIX))),
                ])
            }),
        ),
        ("title", Value::str(&v.title)),
        ("body", Value::str(&v.body)),
        ("fields", fields_json(&v.fields)),
        ("notices", Value::List(v.notes.iter().map(notice_json).collect())),
        ("diff", v.diff.as_ref().map_or(Value::Null, diff_json)),
        ("hint", opt(v.hint.as_deref())),
        ("actions", Value::List(v.acts.iter().map(act_json).collect())),
        ("open", opt(v.open.as_deref())),
        ("back", Value::dict([("text", Value::str(v.back.0)), ("href", Value::str(&v.back.1))])),
    ])
}

fn parts_json(p: &[(Mark, String)]) -> Value {
    Value::List(p.iter().map(|(m, t)| Value::dict([("mark", Value::str(m.code())), ("text", Value::str(t))])).collect())
}

/// 달라진 곳. 조각은 `cx`(그대로), `del`(빠짐), `ins`(들어감)이다.
fn diff_json(d: &SendDiff) -> Value {
    Value::dict([
        ("role", Value::str(role::SEND_DIFF)),
        ("note", Value::str(&d.note)),
        ("title", d.title.as_ref().map_or(Value::Null, |(b, a)| Value::dict([("before", Value::str(b)), ("after", Value::str(a))]))),
        ("pieces", Value::List(d.pieces.iter().map(|p| parts_json(p)).collect())),
        ("more", Value::int(d.more as i128)),
        ("all", Value::Bool(d.all)),
        ("views", Value::List(d.chips.iter().map(chip_json).collect())),
    ])
}

/// 달라진 곳을 글로: 빠진 것은 지운 줄(`~~ ~~`), 들어간 것은 굵게(`** **`), 그대로인 것은 그대로.
fn diff_md(d: &SendDiff) -> String {
    let mut out = format!("### {} | {}\n\n", words::LIB_DIFF, md_inline(&d.note));
    if let Some((b, a)) = &d.title {
        out.push_str(&format!("- {}: ~~{}~~ **{}**\n\n", words::LIB_DIFF_TITLE, md_inline(b), md_inline(a)));
    }
    for p in &d.pieces {
        let line: String = p
            .iter()
            .map(|(m, t)| {
                // 표시는 앞뒤 빈칸 밖에 둔다(`~~ 낱말~~` 은 지운 줄로 읽히지 않는다)
                let core = t.trim();
                let (lead, tail) = (&t[..t.len() - t.trim_start().len()], &t[t.trim_end().len()..]);
                match m {
                    Mark::Same => t.clone(),
                    _ if core.is_empty() => t.clone(),
                    Mark::Del => format!("{lead}~~{core}~~{tail}"),
                    Mark::Ins => format!("{lead}**{core}**{tail}"),
                }
            })
            .collect();
        out.push_str(&format!("> {}\n\n", md_inline(&line)));
    }
    if d.pieces.is_empty() && d.title.is_none() {
        out.push_str(&format!("{}\n\n", words::LIB_DIFF_NONE));
    }
    if d.more > 0 {
        out.push_str(&format!("{}\n\n", words::lib_diff_more(d.more)));
    }
    out
}

fn send_md(v: &SendView) -> String {
    let head = match v.code {
        "check" => words::LIB_CHECK,
        "resend" => words::LIB_RESEND,
        _ => words::LIB_SENT_ONE,
    };
    let mut out = format!("## {head} | {}\n\n", md_inline(&v.title));
    if let Some((id, t)) = &v.note {
        out.push_str(&format!("{}: [{}]({}{id}.md) #{id}\n\n", words::F_NOTE, md_inline(t), crate::views::item::PREFIX));
    }
    for n in &v.notes {
        out.push_str(&format!("> {} ({})\n\n", md_inline(&n.text), n.code));
    }
    if let Some(d) = &v.diff {
        out.push_str(&diff_md(d));
    }
    for (k, val) in &v.fields {
        out.push_str(&format!("- {k}: {}\n", md_inline(val)));
    }
    if !v.fields.is_empty() {
        out.push('\n');
    }
    // 나갈 본문은 그대로 싣는다(받는 쪽에 가는 글). 울타리는 본문에 없는 길이로
    let fence = "`".repeat(v.body.split('\n').map(|l| l.chars().take_while(|c| *c == '`').count()).max().unwrap_or(0).max(2) + 1);
    out.push_str(&format!("### {}\n\n{fence}text\n{}\n{fence}\n\n", words::LIB_BODY, v.body.trim_end()));
    if let Some(h) = &v.hint {
        out.push_str(&format!("{}\n\n", md_inline(h)));
    }
    for a in &v.acts {
        out.push_str(&act_md(a));
    }
    if !v.acts.is_empty() {
        out.push('\n');
    }
    if let Some(u) = &v.open {
        out.push_str(&format!("[{}]({u})\n\n", words::LIB_OPEN));
    }
    out.push_str(&format!("[{}]({})\n\n", v.back.0, v.back.1));
    out
}

/// 봇이 고치기에 보낼 칸: 판(v)은 늘, 제목, 고칠 수 있으면 본문, 날짜·시각·반복·프로젝트, 틀 칸은 `f.<이름>`.
fn edit_send(e: &Edit) -> Vec<String> {
    let mut send = vec!["v".to_owned(), "title".to_owned()];
    for (on, k) in [
        (e.body.is_some(), "body"),
        (e.day.is_some(), "day"),
        (e.start.is_some(), "start"),
        (e.end.is_some(), "end"),
        (e.end_day.is_some(), "end_day"),
        (e.repeat.is_some(), "repeat"),
        (e.project.is_some(), "project"),
        (e.tags.is_some(), "tags"),
    ] {
        if on {
            send.push(k.to_owned());
        }
    }
    send.extend(e.fields.iter().map(|(k, _)| format!("f.{k}")));
    send
}

fn plan_json(p: &PlanLine) -> Value {
    Value::dict([
        ("key", Value::str(p.key)),
        ("label", Value::str(p.label)),
        ("value", Value::str(&p.value)),
        (
            "links",
            Value::List(
                p.links
                    .iter()
                    .map(|l| {
                        Value::dict([
                            ("title", Value::str(&l.title)),
                            ("href", opt(l.href.as_deref())),
                            ("done", Value::Bool(l.done)),
                            ("remove", l.remove.as_ref().map_or(Value::Null, act_json)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("add", opt(p.add.as_deref())),
        ("actions", Value::List(p.acts.iter().map(act_json).collect())),
        (
            "put",
            p.put.as_ref().map_or(Value::Null, |x| {
                let mut a = act_json(&x.act);
                if let Value::Dict(m) = &mut a {
                    m.insert("send".into(), Value::List(vec![Value::str("text")]));
                }
                a
            }),
        ),
    ])
}

fn change_json(c: &Change) -> Value {
    let strs = |l: &[String]| Value::List(l.iter().map(Value::str).collect());
    match c {
        Change::Memory { title, body } => Value::dict([("title", Value::str(title)), ("body", Value::str(body))]),
        Change::Tags { add, remove } => Value::dict([("add", strs(add)), ("remove", strs(remove))]),
        Change::Text { before, find, replace, after } => Value::dict([
            ("before", Value::str(before)),
            ("find", Value::str(find)),
            ("replace", Value::str(replace)),
            ("after", Value::str(after)),
        ]),
        Change::Split { name, count, titles } => {
            Value::dict([("name", Value::str(name)), ("count", Value::int(*count as i128)), ("titles", strs(titles))])
        }
        Change::Fields(f) => Value::dict([(
            "fields",
            Value::List(
                f.iter()
                    .map(|(k, now, next)| Value::dict([("name", Value::str(k)), ("now", Value::str(now)), ("next", Value::str(next))]))
                    .collect(),
            ),
        )]),
    }
}

fn proposal_json(p: &ProposalView) -> Value {
    let fix = p.fix.as_ref().map_or(Value::Null, |f| {
        let mut a = act_json(&f.act);
        if let Value::Dict(m) = &mut a {
            m.insert("send".into(), Value::List(f.fields.iter().map(|x| Value::str(&x.name)).collect()));
        }
        a
    });
    Value::dict([
        ("role", Value::str(role::PROPOSAL)),
        ("id", Value::str(&p.id)),
        ("kind", Value::str(&p.kind)),
        ("ask", Value::str(p.ask)),
        ("who", p.who.as_ref().map_or(Value::Null, Who::json)),
        ("time", opt(p.time.as_deref())),
        ("why", opt(p.why.as_deref())),
        ("status", Value::str(&p.status)),
        ("live", Value::Bool(p.live)),
        ("later", Value::Bool(p.later)),
        ("warn", opt(p.warn)),
        (
            "item",
            Value::dict([
                ("id", Value::str(&p.item.id)),
                ("title", Value::str(&p.item.title)),
                ("kind", Value::str(p.item.kind.code())),
                ("version", Value::str(&p.item.version)),
                ("href", Value::str(&p.item.href)),
            ]),
        ),
        ("change", change_json(&p.change)),
        ("actions", Value::List(p.acts.iter().map(act_json).collect())),
        ("fix", fix),
    ])
}

fn act_md(a: &Act) -> String {
    let fields: String = a.fields.iter().map(|(k, v)| format!(" {k}={v}")).collect();
    format!("- {}: `{} {}`{fields} ({})\n", a.label(), a.action.method.as_str(), a.path, who_words(a.action.who))
}

fn proposal_md(p: &ProposalView) -> String {
    let mut out = format!("## {} | #{}\n\n", md_inline(p.ask), p.id);
    let mut line: Vec<String> = Vec::new();
    if let Some(w) = &p.who {
        line.push(md_inline(w.name()));
    }
    if let Some(t) = &p.time {
        line.push(t.clone());
    }
    line.push(format!("{}: [{}]({}) v{}", words::PROPOSAL_ITEM, md_inline(&p.item.title), p.item.href, p.item.version));
    out.push_str(&format!("{}\n\n", line.join(" | ")));
    if let Some(w) = &p.why {
        out.push_str(&format!("{}: {}\n\n", words::PROPOSAL_WHY, md_inline(w)));
    }
    out.push_str(&format!("### {}\n\n", words::PROPOSAL_CHANGE));
    match &p.change {
        Change::Memory { title, body } => {
            out.push_str(&format!("**{}**\n\n", md_inline(title)));
            if !body.trim().is_empty() {
                out.push_str(body.trim_end());
                out.push_str("\n\n");
            }
        }
        Change::Tags { add, remove } => {
            for t in add {
                out.push_str(&format!("- {}\n", words::tag_add(t)));
            }
            for t in remove {
                out.push_str(&format!("- {}\n", words::tag_remove(t)));
            }
            out.push('\n');
        }
        Change::Text { before, find, replace, after } => {
            // 앞뒤 글은 줄을 풀어 한 줄로, 바뀌는 곳은 ~~지울 글~~ 과 **넣을 글** 로
            out.push_str(&format!("{} ~~{}~~ **{}** {}\n\n", md_inline(before), md_inline(find), md_inline(replace), md_inline(after)));
        }
        Change::Split { name, count, titles } => {
            out.push_str(&format!("- {}: **{}** | {}\n", words::SPLIT_NAME_LABEL, md_inline(name), words::split_count(*count)));
            for t in titles {
                out.push_str(&format!("- {}\n", md_inline(t)));
            }
            out.push('\n');
        }
        Change::Fields(f) => {
            out.push_str(&format!("| {} | {} | {} |\n|---|---|---|\n", words::PROPOSAL_FIELD, words::PROPOSAL_NOW, words::PROPOSAL_NEXT));
            for (k, now, next) in f {
                out.push_str(&format!("| {} | {} | {} |\n", md_inline(k), md_inline(now), md_inline(next)));
            }
            out.push('\n');
        }
    }
    if p.status != "open" || !p.live {
        out.push_str(&format!("> {} ({})\n\n", words::proposal_state(&p.status), p.status));
    } else if p.later {
        out.push_str(&format!("> {}\n\n", words::PROPOSAL_LATER_UNTIL));
    }
    if let Some(w) = p.warn {
        out.push_str(&format!("> {} ({w})\n\n", md_inline(words::reason(w))));
    }
    for a in &p.acts {
        out.push_str(&act_md(a));
    }
    if let Some(f) = &p.fix {
        let send: Vec<&str> = f.fields.iter().map(|x| x.name.as_str()).collect();
        out.push_str(act_md(&f.act).trim_end());
        out.push_str(&format!(" | {}: {}\n", words::PROPOSAL_FIX, send.join(", ")));
    }
    if !p.acts.is_empty() || p.fix.is_some() {
        out.push('\n');
    }
    out
}

fn item_md(it: &ItemView) -> String {
    let mut out = format!("## {} | {} | #{} | v{}\n\n", it.kind.word(), md_inline(&it.title), it.id, it.version);
    let mut line: Vec<String> = Vec::new();
    if let Some(t) = &it.type_name {
        line.push(md_inline(t));
    }
    if let Some(w) = &it.who {
        line.push(md_inline(w.name()));
    }
    line.extend(it.meta.iter().map(|m| md_inline(m)));
    if !line.is_empty() {
        out.push_str(&format!("{}\n\n", line.join(" | ")));
    }
    if !it.stars.is_empty() {
        let s: Vec<String> = it.stars.iter().map(|(n, h)| format!("[{}]({h}.md)", md_inline(n))).collect();
        out.push_str(&format!("{}: {}\n\n", words::STAR_OF, s.join(", ")));
    }
    if let Some(f) = &it.stars_fix {
        out.push_str(&format!("[{}]({f})\n\n", words::FIX_ITEM_OPEN));
    }
    for p in &it.plan {
        let mut v = if p.value.is_empty() { Vec::new() } else { vec![md_inline(&p.value)] };
        v.extend(p.links.iter().map(|l| {
            let done = if l.done { format!(" ({})", words::PLAN_DONE) } else { String::new() };
            let off =
                l.remove.as_ref().map_or(String::new(), |a| format!(" ({}: `{} {}`)", a.action.label, a.action.method.as_str(), a.path));
            match &l.href {
                Some(h) if h.starts_with('/') => format!("[{}]({h}.md){done}{off}", md_inline(&l.title)),
                Some(h) => format!("[{}]({h}){done}{off}", md_inline(&l.title)),
                None => format!("{}{done}{off}", md_inline(&l.title)),
            }
        }));
        if let Some(a) = &p.add {
            v.push(format!("[{}]({a})", words::LINK_MORE));
        }
        v.extend(p.acts.iter().map(|a| format!("{}: `{} {}`", a.label(), a.action.method.as_str(), a.path)));
        out.push_str(&format!("- {}: {}\n", p.label, v.join(", ")));
        if let Some(x) = &p.put {
            let fields: String = x.act.fields.iter().map(|(k, v)| format!(" {k}={v}")).collect();
            out.push_str(&format!(
                "  - {}: `{} {}` text=\"{}\"{fields} ({})\n",
                x.label,
                x.act.action.method.as_str(),
                x.act.path,
                words::TASK_ATTACH_EXAMPLE,
                who_words(x.act.action.who)
            ));
        }
    }
    for (k, v) in &it.fields {
        out.push_str(&format!("- {}: {}\n", md_inline(k), md_inline(v)));
    }
    if !it.fields.is_empty() || !it.plan.is_empty() {
        out.push('\n');
    }
    if !it.body.trim().is_empty() {
        // 본문은 원문 그대로 둔다(봇이 읽는다). 쪽이면 앞뒤 쪽 주소를 단다
        out.push_str(it.body.trim_end());
        out.push_str("\n\n");
    }
    if let Some(t) = &it.turn {
        let mut line = vec![words::page_of(t.page, t.pages)];
        line.extend(t.prev().map(|n| format!("[{}]({})", words::PREV_PAGE, t.href(n, ".md"))));
        line.extend(t.next().map(|n| format!("[{}]({})", words::NEXT_PAGE, t.href(n, ".md"))));
        out.push_str(&format!("{}\n\n", line.join(" | ")));
    }
    if it.seam_fail {
        out.push_str(&format!("> {} (seam_fail)\n\n", words::SEAM_FAIL));
    }
    if it.long {
        out.push_str(&format!("> {} (body_long)\n\n", words::reason("body_long")));
    }
    if let Some(e) = &it.edit {
        let send = edit_send(e);
        let fields: String = e.act.fields.iter().map(|(k, v)| format!(" {k}={v}")).collect();
        out.push_str(&format!(
            "- {}: `{} {}`{fields} ({}) | {}\n",
            e.act.action.label,
            e.act.action.method.as_str(),
            e.act.path,
            who_words(e.act.action.who),
            send.join(", ")
        ));
        if let Some(why) = e.body_off {
            out.push_str(&format!("  > {} ({why})\n", md_inline(words::reason(why))));
        }
        out.push('\n');
    }
    for a in &it.acts {
        out.push_str(&act_md(a));
    }
    if let Some(v) = &it.versions {
        out.push_str(&format!("- [{}]({v}.md)\n", words::VERSIONS));
    }
    if let Some(u) = &it.upload {
        match &u.form {
            Some(a) => out.push_str(&format!("{} (multipart `file`)\n", act_md(a).trim_end())),
            None => out.push_str(&format!("- [{}]({})\n", words::UPLOAD_OPEN, u.href)),
        }
    }
    if !it.acts.is_empty() || it.versions.is_some() || it.upload.is_some() {
        out.push('\n');
    }
    if let Some(f) = &it.stars_form {
        out.push_str(&fix_md(f));
    }
    if let Some(f) = &it.link_form {
        out.push_str(&link_form_md(f));
    }
    if let Some(s) = &it.send {
        out.push_str(&format!("### {}\n\n", words::LIBRETTO));
        if let Some(l) = &s.line {
            out.push_str(&format!("{}\n\n", md_inline(l)));
        }
        if let Some((t, h)) = &s.go {
            out.push_str(&format!("[{t}]({h}.md)\n\n"));
        }
        if let Some(u) = &s.open {
            out.push_str(&format!("[{}]({u})\n\n", words::LIB_OPEN));
        }
    }
    if !it.margin.is_empty() {
        out.push_str(&format!("### {}\n\n", words::MARGIN_TITLE));
        for r in &it.margin {
            row_md(&mut out, r);
        }
        out.push('\n');
    }
    out
}

fn bot_json(b: &BotCard) -> Value {
    Value::dict([
        ("role", Value::str(role::BOT)),
        ("actor", Value::str(&b.actor)),
        ("who", b.who.json()),
        ("job", opt(b.role.as_deref())),
        ("state", Value::str(b.state.code())),
        ("state_label", Value::str(b.state.word())),
        ("today", Value::int(b.today as i128)),
        ("last", opt(b.last.as_deref())),
        ("asks", Value::int(b.asks as i128)),
        ("href", opt(b.href.as_deref())),
        ("rule", Value::str(b.rule)),
        ("sets", Value::List(b.sets.iter().map(row_json).collect())),
        ("more", Value::int(b.more as i128)),
    ])
}

fn set_json(v: &SetView) -> Value {
    let rows = |l: &[Row]| Value::List(l.iter().map(row_json).collect());
    Value::dict([
        ("role", Value::str(role::SET)),
        ("id", Value::str(&v.id)),
        ("actor", Value::str(&v.actor)),
        ("who", v.who.as_ref().map_or(Value::Null, Who::json)),
        ("title", Value::str(&v.title)),
        ("why", opt(v.why.as_deref())),
        ("source", opt(v.source.as_deref())),
        ("when", Value::str(&v.when)),
        ("state", opt(v.state.as_deref())),
        ("live", Value::Bool(v.live)),
        ("reverted", Value::Bool(v.reverted)),
        ("items", rows(&v.items)),
        ("links", rows(&v.links)),
        ("kept", rows(&v.kept)),
        ("actions", Value::List(v.acts.iter().map(act_json).collect())),
        ("bot_href", Value::str(&v.bot_href)),
    ])
}

fn opt_str(v: Option<&String>) -> Value {
    v.map_or(Value::Null, Value::str)
}

/// 바깥 연결의 스위치. 없으면 null.
fn door_json(d: Option<&DoorView>) -> Value {
    match d {
        None => Value::Null,
        Some(d) => Value::dict([
            ("open", Value::Bool(d.open)),
            ("at", opt_str(d.at.as_ref())),
            ("marked", d.marked.map_or(Value::Null, |n| Value::int(n as i128))),
            ("tokens", Value::int(d.tokens as i128)),
            ("until", opt_str(d.until.as_ref())),
            ("last_read", opt_str(d.last_read.as_ref())),
            ("action", d.act.as_ref().map_or(Value::Null, act_json)),
            (
                "send",
                d.send.as_ref().map_or(Value::Null, |s| {
                    Value::dict([
                        ("ready", Value::Bool(s.ready)),
                        ("site", opt(s.site.as_deref())),
                        ("token", Value::Bool(s.token)),
                        ("done", Value::int(s.done as i128)),
                        ("fix", Value::int(s.fix as i128)),
                        ("sending", Value::int(s.sending as i128)),
                        ("last_done", opt(s.last_done.as_deref())),
                    ])
                }),
            ),
        ]),
    }
}

fn module_json(m: &LinkView) -> Value {
    let error = match m.link {
        Link::Hidden(code) => Value::dict([("error", Value::str(code)), ("text", Value::str(words::reason(code)))]),
        _ => Value::Null,
    };
    Value::dict([
        ("role", Value::str(role::MODULE)),
        ("name", Value::str(m.name)),
        ("title", Value::str(m.title)),
        ("text", Value::str(m.role)),
        ("state", Value::str(m.link.code())),
        ("state_text", Value::str(m.link.word())),
        ("in_menu", Value::Bool(m.link.in_menu())),
        ("href", Value::str(&m.href)),
        ("door", door_json(m.door.as_ref())),
        ("unknown", error),
        ("fields", Value::List(m.fields.iter().map(|(k, v)| Value::dict([("name", Value::str(*k)), ("value", Value::str(v))])).collect())),
        ("rule", Value::str(m.rule)),
    ])
}

fn modules_json(m: &[ModuleLine]) -> Value {
    Value::dict([
        ("role", Value::str(role::MODULES)),
        (
            "modules",
            Value::List(
                m.iter()
                    .map(|x| Value::dict([("name", Value::str(x.name)), ("title", Value::str(x.title)), ("on", Value::Bool(x.on))]))
                    .collect(),
            ),
        ),
        ("note", Value::str(words::MODULES_NOTE)),
    ])
}

fn bot_md(b: &BotCard) -> String {
    let mut out = format!("## {} | {}\n\n", md_inline(b.who.name()), b.state.word());
    let mut line: Vec<String> = Vec::new();
    if let Some(r) = &b.role {
        line.push(md_inline(r));
    }
    line.push(words::bot_today(b.today));
    if let Some(l) = &b.last {
        line.push(words::bot_last(l));
    }
    if b.asks > 0 {
        line.push(words::bot_asks(b.asks));
    }
    out.push_str(&format!("{}\n\n", line.join(" | ")));
    if let Some(h) = &b.href {
        out.push_str(&format!("[{}]({h}.md)\n\n", words::BOT_MORE));
    }
    out.push_str(&format!("### {}\n\n", words::BOT_SETS));
    if b.sets.is_empty() {
        out.push_str(&format!("{}\n\n", words::EMPTY_SETS));
    } else {
        for r in &b.sets {
            row_md(&mut out, r);
        }
        if b.more > 0 {
            out.push_str(&format!("{}\n", words::more(b.more)));
        }
        out.push('\n');
    }
    out.push_str(&format!("> {}\n\n", b.rule));
    out
}

fn set_md(v: &SetView) -> String {
    let mut out = format!("## {} | #{}\n\n", md_inline(&v.title), v.id);
    let mut line: Vec<String> = Vec::new();
    if let Some(w) = &v.who {
        line.push(format!("[{}]({}.md)", md_inline(w.name()), v.bot_href));
    }
    line.push(v.when.clone());
    out.push_str(&format!("{}\n\n", line.join(" | ")));
    if let Some(w) = &v.why {
        out.push_str(&format!("- {}: {}\n", words::SET_WHY, md_inline(w)));
    }
    if let Some(s) = &v.source {
        out.push_str(&format!("- {}: {}\n", words::SET_FROM, md_inline(s)));
    }
    if v.why.is_some() || v.source.is_some() {
        out.push('\n');
    }
    if let Some(st) = &v.state {
        out.push_str(&format!("> {}\n\n", md_inline(st)));
    }
    for (title, rows) in [(words::SET_KEPT, &v.kept), (words::SET_ITEMS, &v.items), (words::SET_LINKS, &v.links)] {
        if rows.is_empty() {
            continue;
        }
        out.push_str(&format!("### {title}\n\n"));
        for r in rows {
            row_md(&mut out, r);
        }
        out.push('\n');
    }
    for a in &v.acts {
        out.push_str(&act_md(a));
    }
    if !v.acts.is_empty() {
        out.push('\n');
    }
    out
}

fn modules_md(m: &[ModuleLine]) -> String {
    let mut out = format!("## {}\n\n", words::MODULES_TITLE);
    for l in m {
        out.push_str(&format!("- {} ({}) | {}\n", l.title, l.name, if l.on { words::MODULE_ON } else { words::MODULE_OFF }));
    }
    out.push_str(&format!("\n> {}\n\n", words::MODULES_NOTE));
    out
}

fn module_md(m: &LinkView) -> String {
    let mut out = format!("## {} | {}\n\n", m.title, m.link.word());
    out.push_str(&format!("{}\n\n", m.role));
    if let Link::Hidden(code) = m.link {
        out.push_str(&format!("> {} ({code})\n\n", words::reason(code)));
    }
    for (k, v) in &m.fields {
        out.push_str(&format!("- {k}: {}\n", md_inline(v)));
    }
    if !m.fields.is_empty() {
        out.push('\n');
    }
    if !m.head {
        out.push_str(&format!("[{}]({}.md)\n\n", words::module_open(m.title), m.href));
    }
    if let Some(a) = m.door.as_ref().and_then(|d| d.act.as_ref()) {
        out.push_str(&act_md(a));
        out.push('\n');
    }
    out.push_str(&format!("> {}\n\n", m.rule));
    out
}

/// 구역 하나의 .json(공용, 프로젝트 화면도 쓴다).
pub(crate) fn section_json(s: &Section) -> Value {
    Value::dict([
        ("role", Value::str(role::SECTION)),
        ("section", Value::str(s.role)),
        ("title", Value::str(s.title)),
        (
            "groups",
            Value::List(
                s.groups
                    .iter()
                    .map(|g| {
                        Value::dict([("label", opt(g.label.as_deref())), ("rows", Value::List(g.rows.iter().map(row_json).collect()))])
                    })
                    .collect(),
            ),
        ),
        ("more", Value::int(s.more as i128)),
        ("more_href", opt(s.more_href.as_deref())),
        ("next", opt(s.next.as_deref())),
        ("empty", Value::str(s.empty)),
    ])
}

fn block_json(b: &Block) -> Value {
    match b {
        Block::Item(it) => item_json(it),
        Block::Proposal(p) => proposal_json(p),
        Block::Bot(c) => bot_json(c),
        Block::Set(v) => set_json(v),
        Block::Modules(m) => modules_json(m),
        Block::Module(m) => module_json(m),
        Block::Seat(b) => seat_json(b),
        Block::Fail(f) => {
            let mut m: Vec<(&str, Value)> = vec![
                ("role", Value::str(role::FAIL)),
                ("kind", Value::str(f.kind.code())),
                ("code", Value::str(f.code)),
                ("title", Value::str(f.kind.title())),
                ("text", Value::str(&f.text)),
                (
                    "go",
                    Value::List(
                        f.go.iter()
                            .map(|(g, h)| {
                                Value::dict([("go", Value::str(g.code())), ("text", Value::str(g.label())), ("href", Value::str(h))])
                            })
                            .collect(),
                    ),
                ),
            ];
            if let Some(s) = f.retry {
                m.push(("retry_after", Value::int(i128::from(s))));
            }
            if let Some(k) = &f.kept {
                let fields =
                    k.fields.iter().map(|x| Value::dict([("name", Value::str(&x.name)), ("value", Value::str(&x.value))])).collect();
                m.push(("kept", Value::dict([("action", Value::str(&k.action)), ("fields", Value::List(fields))])));
            }
            Value::Dict(m.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
        }
        Block::Notice(n) => notice_json(n),
        Block::Send(v) => send_json(v),
        Block::Notes(v) => crate::notes::to_json(v),
        Block::NoteList(v) => crate::note_list::to_json(v),
        Block::NowBar(n) => Value::dict([
            ("role", Value::str(role::NOWBAR)),
            ("at", Value::str(&n.at)),
            ("time", Value::str(&n.time)),
            ("date", Value::str(&n.date)),
            ("waiting", Value::int(n.waiting as i128)),
        ]),
        Block::Score(s) => Value::dict([
            ("role", Value::str(role::SCORE)),
            ("now", Value::int(i128::from(s.now))),
            (
                "lanes",
                Value::List(
                    s.lanes
                        .iter()
                        .map(|l| {
                            Value::dict([
                                ("who", l.who.json()),
                                ("marks", Value::List(l.marks.iter().map(|m| Value::int(i128::from(*m))).collect())),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
        Block::Section(s) => section_json(s),
        Block::Map(m) => map_json(m),
        Block::Star(h) => star_json(h),
        Block::Split(f) => split_json(f),
        Block::Fix(f) => fix_json(f),
        Block::Rename(f) => Value::dict([
            ("role", Value::str(role::STAR_RENAME)),
            ("action", act_json(&f.act)),
            ("name", Value::str(&f.name)),
            ("cancel", Value::str(&f.cancel)),
        ]),
        Block::Merge(f) => merge_json(f),
        Block::Ledger(v) => crate::ledger::to_json(v),
        Block::Memory(v) => crate::memory::to_json(v),
        Block::Cal(v) => crate::events::to_json(v),
        Block::FindBar(b) => find_bar_json(b),
        Block::Later(l) => Value::dict([("role", Value::str(l.role)), ("href", Value::str(&l.href))]),
        Block::Meals(v) => crate::meals::to_json(v),
        Block::Ms(v) => crate::ms::to_json(v),
        Block::Types(v) => crate::note_types::to_json(v),
        Block::Routines(v) => crate::routines::to_json(v),
        Block::Projects(v) => crate::views::projects::list_json(v),
        Block::Project(v) => crate::views::projects::page_json(v),
        Block::People(v) => crate::views::people::list_json(v),
        Block::Person(v) => crate::views::people::page_json(v),
        Block::Review(p) => crate::views::review::to_json(p),
        Block::Links(l) => Value::dict([
            ("role", Value::str(l.role)),
            ("links", Value::List(l.rows.iter().map(|(t, u)| Value::dict([("text", Value::str(*t)), ("href", Value::str(u))])).collect())),
        ]),
        Block::NoteImport(v) => crate::note_import::to_json(v),
    }
}

/// 찾기 칸(공용 부품)의 .json: 가는 곳, 지금 찾는 말, 함께 보낼 칸, 거르기 칩.
pub(crate) fn find_bar_json(b: &FindBar) -> Value {
    Value::dict([
        ("role", Value::str(role::FIND_BAR)),
        ("action", Value::str(&b.action)),
        ("q", Value::str(&b.q)),
        ("keep", Value::Dict(b.keep.iter().map(|(k, v)| ((*k).to_owned(), Value::str(v))).collect())),
        ("chips", Value::List(b.chips.iter().map(chip_json).collect())),
    ])
}

fn chip_json(c: &Chip) -> Value {
    Value::dict([
        ("code", Value::str(c.code)),
        ("label", Value::str(&c.label)),
        ("count", c.count.map_or(Value::Null, |n| Value::int(n as i128))),
        ("href", Value::str(&c.href)),
        ("here", Value::Bool(c.here)),
    ])
}

fn map_json(m: &MapView) -> Value {
    Value::dict([
        ("role", Value::str(role::STAR_MAP)),
        (
            "center",
            Value::dict([("name", Value::str(&m.center.0)), ("href", Value::str(&m.center.1)), ("here", Value::Bool(m.center_here))]),
        ),
        (
            "stars",
            Value::List(
                m.stars
                    .iter()
                    .map(|x| {
                        Value::dict([
                            ("id", Value::str(&x.id)),
                            ("name", Value::str(&x.name)),
                            ("href", Value::str(&x.href)),
                            ("total", Value::int(x.total as i128)),
                            ("today", Value::int(x.today as i128)),
                            ("here", Value::Bool(x.here)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("chips", Value::List(m.chips.iter().map(chip_json).collect())),
    ])
}

fn star_json(h: &StarHead) -> Value {
    Value::dict([
        ("role", Value::str(role::STAR)),
        ("id", opt(h.id.as_deref())),
        ("name", Value::str(&h.name)),
        (
            "crumbs",
            Value::List(h.crumbs.iter().map(|(n, href)| Value::dict([("name", Value::str(n)), ("href", Value::str(href))])).collect()),
        ),
        ("counts", Value::List(h.counts.iter().map(Value::str).collect())),
        ("note", opt(h.note.as_deref())),
        ("split", h.split.as_ref().map_or(Value::Null, split_card_json)),
        ("split_open", opt(h.split_open.as_deref())),
        ("fix_open", opt(h.fix_open.as_deref())),
        ("rename_open", opt(h.rename_open.as_deref())),
        ("merge_open", opt(h.merge_open.as_deref())),
        ("merged", h.merged.as_ref().map_or(Value::Null, |(t, href)| Value::dict([("text", Value::str(t)), ("href", Value::str(href))]))),
        ("chips", Value::List(h.chips.iter().map(chip_json).collect())),
    ])
}

fn split_card_json(c: &SplitCard) -> Value {
    Value::dict([
        ("code", Value::str(c.code)),
        ("who", c.who.as_ref().map_or(Value::Null, Who::json)),
        ("ask", Value::str(&c.ask)),
        ("note", opt(c.note.as_deref())),
        ("titles", Value::List(c.titles.iter().map(Value::str).collect())),
        ("actions", Value::List(c.acts.iter().map(act_json).collect())),
        ("fix", opt(c.fix.as_deref())),
        ("href", opt(c.href.as_deref())),
    ])
}

fn pick_json(p: &Pick) -> Value {
    Value::dict([
        ("name", Value::str(p.name)),
        ("value", Value::str(&p.value)),
        ("label", Value::str(&p.label)),
        ("meta", Value::List(p.meta.iter().map(Value::str).collect())),
        ("on", Value::Bool(p.on)),
    ])
}

fn star_groups_json(to: &[StarGroup]) -> Value {
    Value::List(
        to.iter()
            .map(|g| {
                Value::dict([
                    ("label", opt(g.label.as_deref())),
                    (
                        "stars",
                        Value::List(g.stars.iter().map(|(id, n)| Value::dict([("id", Value::str(id)), ("name", Value::str(n))])).collect()),
                    ),
                ])
            })
            .collect(),
    )
}

fn merge_json(f: &MergeForm) -> Value {
    let plan = f.plan.as_ref().map_or(Value::Null, |p| {
        Value::dict([
            ("into", Value::dict([("name", Value::str(&p.into.0)), ("href", Value::str(&p.into.1))])),
            ("ask", Value::str(&p.ask)),
            ("counts", Value::List(p.counts.iter().map(Value::str).collect())),
            ("notes", Value::List(p.notes.iter().map(Value::str).collect())),
            ("refuse", p.refuse.as_ref().map_or(Value::Null, |(c, t)| Value::dict([("code", Value::str(*c)), ("text", Value::str(t))]))),
            ("reverse", opt(p.reverse.as_deref())),
            ("subs", Value::List(p.subs.iter().map(chip_json).collect())),
            ("rows", Value::List(p.rows.iter().map(row_json).collect())),
            ("more", Value::int(p.more as i128)),
            ("action", p.act.as_ref().map_or(Value::Null, act_json)),
        ])
    });
    Value::dict([
        ("role", Value::str(role::STAR_MERGE)),
        (
            "choose",
            Value::dict([
                ("method", Value::str("GET")),
                ("path", Value::str(&f.base)),
                ("fields", Value::dict([("merge", Value::str("1"))])),
            ]),
        ),
        ("to", star_groups_json(&f.to)),
        ("to_on", opt(f.to_on.as_deref())),
        ("plan", plan),
        ("cancel", Value::str(&f.cancel)),
    ])
}

fn merge_md(f: &MergeForm) -> String {
    let mut out = format!("## {}\n\n", words::MERGE_TITLE);
    out.push_str(&format!("- {}: `GET {}?merge=1&into=<{}>`\n\n", words::MERGE_LOOK, f.base, words::MERGE_TO_LABEL));
    out.push_str(&format!("### {} (into)\n\n", words::MERGE_TO_LABEL));
    for g in &f.to {
        let head = g.label.as_deref().map(|l| format!("{} | ", md_inline(l))).unwrap_or_default();
        for (id, n) in &g.stars {
            let mark = if f.to_on.as_deref() == Some(id.as_str()) { " (*)" } else { "" };
            out.push_str(&format!("- into={id} | {head}{}{mark}\n", md_inline(n)));
        }
    }
    out.push('\n');
    if let Some(p) = &f.plan {
        out.push_str(&format!("### {} | [{}]({})\n\n{}\n\n", words::MERGE_PLAN, md_inline(&p.into.0), p.into.1, md_inline(&p.ask)));
        if !p.counts.is_empty() {
            out.push_str(&format!("{}\n\n", p.counts.join(" | ")));
        }
        for n in &p.notes {
            out.push_str(&format!("> {}\n", md_inline(n)));
        }
        if !p.notes.is_empty() {
            out.push('\n');
        }
        if let Some((code, t)) = &p.refuse {
            out.push_str(&format!("> {} ({code})\n\n", md_inline(t)));
        }
        if let Some(r) = &p.reverse {
            out.push_str(&format!("[{}]({r})\n\n", words::MERGE_REVERSE));
        }
        if !p.subs.is_empty() {
            out.push_str(&format!("### {}\n\n{}", words::MERGE_SUBS, chips_md(&p.subs)));
        }
        out.push_str(&format!("### {}\n\n", words::MERGE_NOTES));
        for r in &p.rows {
            row_md(&mut out, r);
        }
        if p.rows.is_empty() {
            out.push_str(words::MERGE_NOTES_EMPTY);
            out.push('\n');
        }
        if p.more > 0 {
            out.push_str(&format!("\n{}\n", words::merge_more(p.more)));
        }
        out.push('\n');
        if let Some(a) = &p.act {
            out.push_str(&act_md(a));
            out.push('\n');
        }
    }
    out.push_str(&format!("[{}]({})\n\n", words::MERGE_CANCEL, f.cancel));
    out
}

fn fix_json(f: &FixForm) -> Value {
    let groups =
        f.to.iter()
            .map(|g| {
                Value::dict([
                    ("label", opt(g.label.as_deref())),
                    (
                        "stars",
                        Value::List(g.stars.iter().map(|(id, n)| Value::dict([("id", Value::str(id)), ("name", Value::str(n))])).collect()),
                    ),
                ])
            })
            .collect();
    Value::dict([
        ("role", Value::str(role::STAR_FIX)),
        ("code", Value::str(f.code)),
        ("action", act_json(&f.act)),
        ("picks", Value::List(f.picks.iter().map(pick_json).collect())),
        ("next", opt(f.next.as_deref())),
        ("to", Value::List(groups)),
        ("to_on", opt(f.to_on.as_deref())),
        ("do", Value::List(["remove", "move"].iter().map(|d| Value::str(*d)).collect())),
        ("hint", opt(f.hint.as_deref())),
        ("cancel", Value::str(&f.cancel)),
    ])
}

fn split_json(f: &SplitForm) -> Value {
    Value::dict([
        ("role", Value::str(role::STAR_SPLIT)),
        ("action", act_json(&f.act)),
        ("name", Value::str(&f.name)),
        ("groups", Value::List(f.groups.iter().map(pick_json).collect())),
        ("notes", Value::List(f.notes.iter().map(pick_json).collect())),
        ("more", Value::int(f.more as i128)),
        ("own", Value::int(f.own as i128)),
        ("cancel", Value::str(&f.cancel)),
    ])
}

fn chips_md(chips: &[Chip]) -> String {
    let parts: Vec<String> = chips
        .iter()
        .map(|c| {
            let label = match c.count {
                Some(n) => format!("{} {n}", md_inline(&c.label)),
                None => md_inline(&c.label),
            };
            if c.here { format!("**{label}**") } else { format!("[{label}]({})", c.href) }
        })
        .collect();
    if parts.is_empty() { String::new() } else { format!("{}\n\n", parts.join(" | ")) }
}

fn map_md(m: &MapView) -> String {
    let here = if m.center_here { format!(" | {}", words::STARS_HERE) } else { String::new() };
    let mut out = format!("## {} | [{}]({}){here}\n\n", words::STARS_MAP, md_inline(&m.center.0), m.center.1);
    for x in &m.stars {
        let mut cells = vec![format!("[{}]({})", md_inline(&x.name), x.href), words::star_total(x.total)];
        if x.today > 0 {
            cells.push(words::star_today(x.today));
        }
        if x.here {
            cells.push(words::STARS_HERE.to_owned());
        }
        out.push_str(&format!("- {} | #{}\n", cells.join(" | "), x.id));
    }
    if m.stars.is_empty() {
        out.push_str(words::STARS_EMPTY);
        out.push('\n');
    }
    out.push('\n');
    out.push_str(&chips_md(&m.chips));
    out
}

fn star_md(h: &StarHead) -> String {
    let mut out = String::new();
    if !h.crumbs.is_empty() {
        let c: Vec<String> = h.crumbs.iter().map(|(n, href)| format!("[{}]({href})", md_inline(n))).collect();
        out.push_str(&format!("{} | {}\n\n", c.join(" | "), md_inline(&h.name)));
    }
    if !h.counts.is_empty() {
        out.push_str(&format!("{}\n\n", h.counts.join(" | ")));
    }
    if let Some(n) = &h.note {
        out.push_str(&format!("> {}\n\n", md_inline(n)));
    }
    if let Some(c) = &h.split {
        out.push_str(&split_card_md(c));
    }
    if let Some(o) = &h.split_open {
        out.push_str(&format!("[{}]({o})\n\n", words::SPLIT_OPEN));
    }
    if let Some(o) = &h.fix_open {
        out.push_str(&format!("[{}]({o})\n\n", words::FIX_OPEN));
    }
    if let Some(o) = &h.rename_open {
        out.push_str(&format!("[{}]({o})\n\n", words::RENAME_OPEN));
    }
    if let Some(o) = &h.merge_open {
        out.push_str(&format!("[{}]({o})\n\n", words::MERGE_OPEN));
    }
    if let Some((t, href)) = &h.merged {
        out.push_str(&format!("[{}]({href})\n\n", md_inline(t)));
    }
    out.push_str(&chips_md(&h.chips));
    out
}

fn split_card_md(c: &SplitCard) -> String {
    let mut out = format!("### {} ({})\n\n", md_inline(&c.ask), c.code);
    if let Some(w) = &c.who {
        out.push_str(&format!("{}\n\n", md_inline(w.name())));
    }
    if let Some(n) = &c.note {
        out.push_str(&format!("> {}\n\n", md_inline(n)));
    }
    for t in &c.titles {
        out.push_str(&format!("- {}\n", md_inline(t)));
    }
    if !c.titles.is_empty() {
        out.push('\n');
    }
    for a in &c.acts {
        out.push_str(&act_md(a));
    }
    if let Some(f) = &c.fix {
        out.push_str(&format!("- [{}]({f})\n", words::SPLIT_FIX));
    }
    if let Some(h) = &c.href {
        out.push_str(&format!("- [{}]({h})\n", words::PROPOSAL_TITLE));
    }
    out.push('\n');
    out
}

fn picks_md(title: &str, list: &[Pick]) -> String {
    let mut o = format!("### {title}\n\n");
    for p in list {
        let mark = if p.on { "[x]" } else { "[ ]" };
        let mut cells = vec![md_inline(&p.label)];
        cells.extend(p.meta.iter().map(|m| md_inline(m)));
        o.push_str(&format!("- {mark} {}={} | {}\n", p.name, p.value, cells.join(" | ")));
    }
    o.push('\n');
    o
}

fn fix_md(f: &FixForm) -> String {
    let mut out = format!("## {}\n\n", if f.code == "item" { words::FIX_ITEM_TITLE } else { words::FIX_TITLE });
    out.push_str(&act_md(&f.act));
    out.push_str(&format!("- do=remove ({}) | do=move ({}, to)\n\n", words::FIX_REMOVE, words::FIX_MOVE));
    out.push_str(&picks_md(f.picks_title, &f.picks));
    if f.picks.is_empty() {
        out.push_str(&format!("{}\n\n", f.picks_empty));
    }
    if let Some(n) = &f.next {
        out.push_str(&format!("[{}]({n})\n\n", words::NEXT_PAGE));
    }
    out.push_str(&format!("### {} (to)\n\n", words::FIX_TO_LABEL));
    for g in &f.to {
        let head = g.label.as_deref().map(|l| format!("{} | ", md_inline(l))).unwrap_or_default();
        for (id, n) in &g.stars {
            let mark = if f.to_on.as_deref() == Some(id.as_str()) { " (*)" } else { "" };
            out.push_str(&format!("- to={id} | {head}{}{mark}\n", md_inline(n)));
        }
    }
    out.push('\n');
    if let Some(h) = &f.hint {
        out.push_str(&format!("> {}\n\n", md_inline(h)));
    }
    out.push_str(&format!("> {}\n\n[{}]({})\n\n", words::FIX_KEEP, words::FIX_CANCEL, f.cancel));
    out
}

fn split_md(f: &SplitForm) -> String {
    let mut out = format!("## {}\n\n", words::SPLIT_TITLE);
    out.push_str(&act_md(&f.act));
    out.push_str(&format!("- name: {} ({})\n", md_inline(&f.name), words::SPLIT_NAME_LABEL));
    out.push('\n');
    if !f.groups.is_empty() {
        out.push_str(&picks_md(words::SPLIT_GROUPS, &f.groups));
    }
    out.push_str(&picks_md(words::SPLIT_NOTES, &f.notes));
    if f.more > 0 {
        out.push_str(&format!("{}\n\n", words::split_more(f.more)));
    }
    out.push_str(&format!("> {}\n\n[{}]({})\n\n", words::SPLIT_KEEP, words::SPLIT_CANCEL, f.cancel));
    out
}

fn seat_json(b: &SeatBox) -> Value {
    let (state, code, why, form) = match b {
        SeatBox::Start => ("start", None, None, Some(crate::seat::PATH)),
        SeatBox::Waiting { code, approved, .. } => {
            (if *approved { "approved" } else { "waiting" }, Some(code.as_str()), None, Some("/pair/finish"))
        }
        SeatBox::Approve { .. } => ("approve", None, None, Some("/pair/approve")),
        SeatBox::Off { why } => ("off", None, Some(*why), None),
    };
    Value::dict([
        ("role", Value::str(role::SEAT)),
        ("state", Value::str(state)),
        ("code", opt(code)),
        ("error", opt(why)),
        ("post", opt(form)),
        ("waiting", Value::int(if let SeatBox::Approve { waiting } = b { *waiting as i128 } else { 0 })),
    ])
}

fn seat_md(b: &SeatBox) -> String {
    match b {
        SeatBox::Start => {
            format!("## {}\n\n{}\n\n- {}: `POST {}`\n\n", words::SEAT_TITLE, words::SEAT_START, words::SEAT_ASK, crate::seat::PATH)
        }
        SeatBox::Waiting { code, approved, .. } => format!(
            "## {}\n\n{}\n\n**{}**\n\n- {}: `POST /pair/finish`\n\n",
            words::SEAT_TITLE,
            if *approved { words::SEAT_APPROVED } else { words::SEAT_WAITING },
            words::seat_code(code),
            words::SEAT_FINISH
        ),
        SeatBox::Approve { waiting } => {
            format!("> {} ({waiting})\n\n- {}: `POST /pair/approve` code=\n\n", words::SEAT_APPROVE_NOTE, words::SEAT_APPROVE)
        }
        SeatBox::Off { why } => format!("> {} ({why})\n\n", words::reason(why)),
    }
}

pub fn to_json(d: &Doc, tz: &str) -> String {
    let mut pairs = vec![
        ("role".to_owned(), Value::str(role::PAGE)),
        ("path".to_owned(), opt(d.path.as_deref())),
        ("title".to_owned(), Value::str(&d.title)),
        ("time_zone".to_owned(), Value::str(tz)),
    ];
    if let Some(e) = d.error {
        pairs.push(("error".to_owned(), Value::str(e)));
    }
    if d.path.is_some() {
        pairs.push((
            "you".to_owned(),
            Value::dict([
                ("as", Value::str(d.you.code)),
                ("can_write", Value::Bool(d.you.can_write())),
                ("read_only", opt(d.you.read_only)),
                ("note", opt(d.you.note)),
            ]),
        ));
    }
    pairs.push(("blocks".to_owned(), Value::List(d.blocks.iter().map(block_json).collect())));
    if d.path.is_some() {
        pairs.push(("actions".to_owned(), Value::List(crate::actions::ACTIONS.iter().map(action_json).collect())));
    }
    let mut out = dumps_indent(&Value::Dict(pairs.into_iter().collect()));
    out.push('\n');
    out
}

/// 마크다운 한 줄 안에 들어갈 글. 줄바꿈과 칸 구분 글자를 풀어 둔다.
fn md_inline(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").replace('|', "/")
}

/// 구역 하나의 .md(공용, 프로젝트 화면도 쓴다).
pub(crate) fn section_md(out: &mut String, s: &Section) {
    out.push_str(&format!("## {}\n\n", s.title));
    if s.rows().next().is_none() {
        out.push_str(&format!("{}\n\n", s.empty));
        return;
    }
    for g in &s.groups {
        if g.rows.is_empty() {
            continue;
        }
        if let Some(l) = &g.label {
            out.push_str(&format!("### {l}\n\n"));
        }
        for r in &g.rows {
            row_md(out, r);
        }
        out.push('\n');
    }
    match (&s.more_href, s.more) {
        (Some(h), n) => out.push_str(&format!("[{}]({h})\n\n", words::more_link(n))),
        (None, n) if n > 0 => out.push_str(&format!("{}\n\n", words::more(n))),
        _ => {}
    }
    if let Some(n) = &s.next {
        out.push_str(&format!("[{}]({n})\n\n", words::NEXT_PAGE));
    }
}

pub(crate) fn row_md(out: &mut String, r: &Row) {
    let mut cells: Vec<String> = Vec::new();
    if let Some(t) = &r.time {
        cells.push(t.clone());
    }
    cells.push(r.kind.word().to_owned());
    cells.push(match &r.href {
        Some(h) => format!("[{}]({h})", md_inline(&r.title)),
        None => md_inline(&r.title),
    });
    if let Some(w) = &r.who {
        cells.push(md_inline(w.name()));
    }
    cells.extend(r.meta.iter().map(|m| md_inline(m)));
    if let Some(id) = &r.id {
        cells.push(format!("#{id}"));
    }
    let mark = if r.done { "[x] " } else { "" };
    out.push_str(&format!("- {mark}{}\n", cells.join(" | ")));
    if let Some(b) = &r.body {
        out.push_str(&format!("  > {}\n", md_inline(b)));
    }
    for a in &r.acts {
        let fields: String = a.fields.iter().map(|(k, v)| format!(" {k}={v}")).collect();
        out.push_str(&format!("  - {}: `{} {}`{fields} ({})\n", a.action.label, a.action.method.as_str(), a.path, who_words(a.action.who)));
    }
}

/// 찾기 칸: 찾는 말과 거르기 칩(링크). 찾는 말을 바꾸려면 `GET <action>?q=` 이다.
pub(crate) fn find_bar_md(b: &FindBar) -> String {
    let mut out = String::new();
    let keep: String = b.keep.iter().map(|(k, v)| format!("&{k}={}", engram_core::py::quote_plus(v))).collect();
    out.push_str(&format!("- {}: `GET {}?q=<찾는 말>{keep}`", b.label, b.action));
    if !b.q.is_empty() {
        out.push_str(&format!(" | {} {}", words::FIND_NOW, md_inline(&b.q)));
    }
    out.push('\n');
    if !b.chips.is_empty() {
        let chips: Vec<String> = b
            .chips
            .iter()
            .map(|c| {
                let label = md_inline(&c.label);
                if c.here { format!("**{label}**") } else { format!("[{label}]({})", c.href) }
            })
            .collect();
        out.push_str(&format!("- {}\n", chips.join(" | ")));
    }
    out.push('\n');
    out
}

pub fn to_md(d: &Doc, tz: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {}\n\n", md_inline(&d.title)));
    if d.path.is_some()
        && let Some(code) = d.you.read_only
    {
        out.push_str(&format!("> {}: {} ({code})\n\n", words::READ_ONLY, md_inline(words::reason(code))));
    }
    for b in &d.blocks {
        match b {
            Block::Notice(n) => out.push_str(&format!("> {} ({})\n\n", md_inline(&n.text), n.code)),
            Block::Seat(b) => out.push_str(&seat_md(b)),
            Block::Fail(f) => {
                out.push_str(&format!("> {} ({})\n\n", md_inline(&f.text), f.code));
                for (g, h) in &f.go {
                    out.push_str(&format!("- [{}]({h})\n", g.label()));
                }
                if !f.go.is_empty() {
                    out.push('\n');
                }
            }
            Block::Item(it) => out.push_str(&item_md(it)),
            Block::Proposal(p) => out.push_str(&proposal_md(p)),
            Block::Bot(c) => out.push_str(&bot_md(c)),
            Block::Set(v) => out.push_str(&set_md(v)),
            Block::Modules(m) => out.push_str(&modules_md(m)),
            Block::Module(m) => out.push_str(&module_md(m)),
            Block::NowBar(n) => {
                out.push_str(&format!("## {} {} | {} | {}\n\n", words::NOW_LABEL, n.time, n.date, tz));
                out.push_str(&format!("{}\n\n", words::waiting_pill(n.waiting)));
            }
            Block::Score(s) => {
                out.push_str(&format!("## {}\n\n", words::SEC_SCORE));
                for l in &s.lanes {
                    out.push_str(&format!("- {} | {}\n", md_inline(l.who.name()), words::changed(l.marks.len())));
                }
                out.push('\n');
            }
            Block::Section(s) => section_md(&mut out, s),
            Block::Send(v) => out.push_str(&send_md(v)),
            Block::Notes(v) => out.push_str(&crate::notes::to_md(v)),
            Block::NoteList(v) => out.push_str(&crate::note_list::to_md(v)),
            Block::Map(m) => out.push_str(&map_md(m)),
            Block::Star(h) => out.push_str(&star_md(h)),
            Block::Split(f) => out.push_str(&split_md(f)),
            Block::Fix(f) => out.push_str(&fix_md(f)),
            Block::Rename(f) => {
                out.push_str(&format!("## {}\n\n", words::RENAME_TITLE));
                out.push_str(&act_md(&f.act));
                out.push_str(&format!("- name: {} ({})\n\n> {}\n\n", md_inline(&f.name), words::RENAME_LABEL, words::RENAME_HINT));
                out.push_str(&format!("[{}]({})\n\n", words::FIX_CANCEL, f.cancel));
            }
            Block::Merge(f) => out.push_str(&merge_md(f)),
            Block::Ledger(v) => out.push_str(&crate::ledger::to_md(v)),
            Block::Memory(v) => out.push_str(&crate::memory::to_md(v)),
            Block::Cal(v) => out.push_str(&crate::events::to_md(v)),
            Block::FindBar(b) => out.push_str(&find_bar_md(b)),
            // 나중에 읽는 칸은 HTML 에만 있다(.md 는 그 자리에 다 읽은 것을 싣는다)
            Block::Later(_) => {}
            Block::Meals(v) => out.push_str(&crate::meals::to_md(v)),
            Block::Ms(v) => out.push_str(&crate::ms::to_md(v)),
            Block::Types(v) => out.push_str(&crate::note_types::to_md(v)),
            Block::Routines(v) => out.push_str(&crate::routines::to_md(v)),
            Block::Projects(v) => out.push_str(&crate::views::projects::list_md(v)),
            Block::Project(v) => out.push_str(&crate::views::projects::page_md(v)),
            Block::People(v) => out.push_str(&crate::views::people::list_md(v)),
            Block::Person(v) => out.push_str(&crate::views::people::page_md(v)),
            Block::Review(p) => out.push_str(&crate::views::review::to_md(p)),
            Block::Links(l) => {
                l.rows.iter().for_each(|(t, u)| out.push_str(&format!("- [{t}]({u})\n")));
                out.push('\n');
            }
            Block::NoteImport(v) => out.push_str(&crate::note_import::to_md(v)),
        }
    }
    if d.path.is_some() {
        out.push_str(&format!("## {}\n\n{}\n\n", words::MD_ACTIONS, words::MD_ACTIONS_NOTE));
        out.push_str("| name | method | path | who | ready |\n|---|---|---|---|---|\n");
        for a in crate::actions::ACTIONS {
            let who = match limit_words(a.limit) {
                Some(l) => format!("{} ({l})", who_words(a.who)),
                None => who_words(a.who).to_owned(),
            };
            out.push_str(&format!("| {} | {} | `{}` | {} | {} |\n", a.name, a.method.as_str(), a.path, who, a.ready));
        }
    }
    out
}

// 회계 화면(`ledger`)이 같은 꼴로 그리게 여는 것.

pub(crate) fn act_value(a: &Act) -> Value {
    act_json(a)
}

pub(crate) fn act_line(a: &Act) -> String {
    act_md(a)
}

pub(crate) fn row_value(r: &Row) -> Value {
    row_json(r)
}

pub(crate) fn row_line(out: &mut String, r: &Row) {
    row_md(out, r)
}

pub(crate) fn chip_value(c: &Chip) -> Value {
    chip_json(c)
}

pub(crate) fn opt_value(v: Option<&str>) -> Value {
    opt(v)
}

pub(crate) fn inline(s: &str) -> String {
    md_inline(s)
}
