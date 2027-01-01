//! 끌 수 있는 모듈. 코어(항목·연결·검색·토큰·운영)는 여기 없고 끌 수 없다.
//!
//! 모듈마다 [`Module`] 하나를 내놓는다. API 와 화면은 켜진 모듈 목록([`Modules`])만 보고, 모듈 이름은 모른다.
//! 꺼진 모듈의 API 경로는 404 `no_route`, 화면은 없는 페이지이고 메뉴에서 빠진다. DB 스키마와 데이터는 그대로 남는다.
//!
//! 설정은 `[modules] enabled = ["manuscript", "work"]`. 표나 칸이 없으면 모두 켜진다. 모르는 이름은 한 줄 남기고 뺀다.

/// 모듈이 지키는 약속. 경로와 토큰 범위를 내놓는다. 마이그레이션·AI 일은 모듈을 옮기면서 더한다.
pub trait Module: Sync {
    /// 설정에 쓰는 이름(`[a-z]+`).
    fn name(&self) -> &'static str;
    /// 화면에 보이는 이름.
    fn title(&self) -> &'static str;
    /// API 경로 머리. `"/ms"` 는 `/ms` 와 `/ms/…` 를 덮는다.
    fn api(&self) -> &'static [&'static str];
    /// 화면 경로 머리. 덮는 방식은 [`Module::api`] 와 같다.
    fn screens(&self) -> &'static [&'static str];
    /// 이 쓰기 경로가 work 범위면 되는지(기본은 write). 본문을 바로 바꾸지 않고 사람이 반영하는 쓰기만 work 다.
    fn work_write(&self, _path: &str) -> bool {
        false
    }
    /// 이 읽기(GET) 경로가 요구하는 범위. 기본은 read 다. 장부처럼 read 토큰을 가진 봇 모두에게 보이면 안 되는 모듈만
    /// 자기 범위(예: `ledger`)를 돌려준다. read·work·write 가 아닌 범위는 토큰 없이는 읽을 수 없다([`needs_token`]).
    fn read_scope(&self, _path: &str) -> &'static str {
        "read"
    }
    /// 이 쓰기 경로가 요구하는 범위. 기본은 [`Module::work_write`] 를 따라 work 또는 write 다. 장부처럼 자기 범위를 가진
    /// 모듈은 `ledger`·`owner` 를 돌려준다. read·work·write 가 아닌 범위는 토큰 없이는 쓸 수 없다([`needs_token`]).
    fn write_scope(&self, path: &str) -> &'static str {
        if self.work_write(path) { "work" } else { "write" }
    }
    /// 엔그램 글이 바깥 시스템으로 가는 연결인지(론도는 가져가고, 리베레토에는 엔그램이 보낸다). 연결은 설정(`[modules] enabled`)에 있어도 주인이 스위치로 열어야
    /// 쓰인다(처음엔 닫힘, DB `core.module_switches`). 설정은 이 엔그램에 그 연결이 있는지, 스위치는 지금 열지를 정한다.
    /// 스위치는 [`Module::api`] 첫 머리로 읽고(`GET`) `<머리>/switch` 로 바꾼다(`POST`, 주인만).
    fn door(&self) -> bool {
        false
    }
}

struct Manuscript;

impl Module for Manuscript {
    fn name(&self) -> &'static str {
        "manuscript"
    }
    fn title(&self) -> &'static str {
        "원고"
    }
    fn api(&self) -> &'static [&'static str] {
        &["/ms"]
    }
    fn screens(&self) -> &'static [&'static str] {
        &["/write"]
    }
    /// 제안과 지적은 본문을 바꾸지 않고 사람이 수락하거나 고쳐야 반영되니, write 없는 봇도 원고 협업을 할 수 있다.
    /// 제안 수락·거절과 지적 표시(`/ms/finding/set`)는 write 다.
    fn work_write(&self, path: &str) -> bool {
        matches!(path, "/ms/proposal" | "/ms/findings")
    }
}

/// 작업판. 대시보드·봇·프로젝트 화면은 작업판 읽기가 실패해도 빈 칸으로 그린다(`work_read`).
struct Work;

impl Module for Work {
    fn name(&self) -> &'static str {
        "work"
    }
    fn title(&self) -> &'static str {
        "작업판"
    }
    fn api(&self) -> &'static [&'static str] {
        &["/work"]
    }
    fn screens(&self) -> &'static [&'static str] {
        &["/dev"]
    }
    fn work_write(&self, path: &str) -> bool {
        path.starts_with("/work/")
    }
}

/// AI 담당. 모듈마다 맡을 AI 와 모델을 고르고, 러너가 남긴 기록을 읽는다.
struct Agent;

impl Module for Agent {
    fn name(&self) -> &'static str {
        "agent"
    }
    fn title(&self) -> &'static str {
        "AI 담당"
    }
    fn api(&self) -> &'static [&'static str] {
        &["/agent"]
    }
    fn screens(&self) -> &'static [&'static str] {
        &["/ai"]
    }
}

/// 장부(관리용 가계부 + 사업 손익). read 토큰을 가진 봇에게 보이지 않게 읽기·쓰기 모두 `ledger` 범위다.
/// 봇이 할 수 있는 것은 초안·가져오기·영수증 붙이기까지다. 확정·잠금·계정 고치기·받은 내역 정하기는 `ledger_owner`
/// (주인이 장부 관리를 맡긴 봇이 자기 이름으로 한다)이고, void·잠금 풀기·이관처럼 되돌리기 어려운 것은 `owner` 다.
/// write 는 ledger 를 품지 않아 write 를 가진 개발봇도 장부를 못 본다. 화면(`/ledger`)은 L3 에서 더한다.
struct Ledger;

impl Module for Ledger {
    fn name(&self) -> &'static str {
        "ledger"
    }
    fn title(&self) -> &'static str {
        "회계"
    }
    fn api(&self) -> &'static [&'static str] {
        &["/ledger"]
    }
    fn screens(&self) -> &'static [&'static str] {
        &["/ledger"]
    }
    /// 받은 내역(봇이 넣은 명세서 줄 원본)은 소유자와 장부를 맡은 봇(ledger_owner)만 본다.
    fn read_scope(&self, path: &str) -> &'static str {
        if path == LEDGER_INBOX { "ledger_owner" } else { "ledger" }
    }
    fn write_scope(&self, path: &str) -> &'static str {
        if path == LEDGER_INBOX {
            "ledger_inbox"
        } else if LEDGER_BOT_WRITES.contains(&path) {
            "ledger"
        } else if LEDGER_OWNER_WRITES.contains(&path) {
            "ledger_owner"
        } else {
            "owner"
        }
    }
}

/// 론도 연결. 론도(개발 일을 다른 AI 에게 맡기는 도구)가 일을 맡기기 전에 사용자가 태그 [`RONDO_TAG`] 로 표시한 확인된
/// 기억을 읽어 지시서 앞에 붙인다. 그 글은 다른 회사 AI 에게 넘어가니 [`Module::door`] 연결이다. 론도 토큰(범위 `rondo`)은
/// [`RONDO_GETS`] 두 길만 쓰고, 스위치가 닫혀 있으면 두 길 모두 404 `connection_off` 다. 론도는 401·403 이면 일을 멈추고
/// 사용자에게 묻고, 그 밖의 답이면 기억 없이 그대로 돈다. 스위치 읽기(`GET /rondo`, 론도 토큰 목록이 든다)와 바꾸기
/// (`POST /rondo/switch`)는 주인만이다.
struct Rondo;

impl Module for Rondo {
    fn name(&self) -> &'static str {
        "rondo"
    }
    fn title(&self) -> &'static str {
        "론도 연결"
    }
    fn api(&self) -> &'static [&'static str] {
        &["/rondo"]
    }
    /// 자기 화면은 없다. 스위치는 새 화면 「연결」과 옛 화면 봇이 한 일(`/bots`) 맨 위 「론도 연결」 카드에 있고,
    /// 옛 대시보드 「AI 작업」과 할 일 「AI가 끝낸 일」 카드는 코어 화면이 그린다.
    fn screens(&self) -> &'static [&'static str] {
        &[]
    }
    fn read_scope(&self, _path: &str) -> &'static str {
        "owner"
    }
    fn write_scope(&self, _path: &str) -> &'static str {
        "owner"
    }
    fn door(&self) -> bool {
        true
    }
}

/// 리베레토 연결. 엔그램이 바깥(리베레토)으로 보내는 첫 길이다. 주인이 노트 하나를 골라 누를 때만 그 노트를 초안 한 편으로
/// 보낸다(engram-link `draft.put.v1`). 보낸 뒤에는 리베레토의 글이 원본이다. 스위치가 닫혀 있으면 보내지 않고, 잠시 끊긴
/// 보내기만 켜진 동안 다시 보낸다. 읽기(상태, 미리보기, 보낸 목록)와 쓰기(스위치, 보내기, 다시 보내기, 취소) 모두 주인만이다.
/// 리베레토는 엔그램을 부르지 않으니 리베레토 토큰 범위는 없다. 받는 쪽 주소와 토큰 파일은 설정 `[libretto]` 에 둔다.
struct Libretto;

impl Module for Libretto {
    fn name(&self) -> &'static str {
        "libretto"
    }
    fn title(&self) -> &'static str {
        "리베레토 연결"
    }
    fn api(&self) -> &'static [&'static str] {
        &["/libretto"]
    }
    /// 옛 화면 `/libretto`(켜기·끄기, 손볼 글, 글 목록)와 그 아래 보낼 글 확인(`/libretto/send/<노트>`), 보낸 글(`/libretto/sends/<줄>`).
    /// 새 화면은 「연결」과 메뉴 칸(`/modules/libretto`)이다.
    fn screens(&self) -> &'static [&'static str] {
        &["/libretto"]
    }
    fn read_scope(&self, _path: &str) -> &'static str {
        "owner"
    }
    fn write_scope(&self, _path: &str) -> &'static str {
        "owner"
    }
    fn door(&self) -> bool {
        true
    }
}

/// PM 연결. 여러 프로젝트를 한곳에서 점검하는 도구(다른 저장소, 같은 맥)가 엔그램의 프로젝트와 할 일을 읽고, 사람이 확정한
/// 점검과 정한 결정을 그 프로젝트의 작업일지에 한 줄씩 남긴다. 프로젝트와 할 일의 원본은 엔그램이다. PM 토큰(범위 `pm`)은
/// [`PM_GETS`] 세 길과 [`PM_RECORD`] 만 쓰고, 스위치가 닫혀 있으면 모두 404 `connection_off` 다. 할 일을 만들거나 고치거나
/// 끝내는 길은 없다. 스위치 읽기(`GET /pm`, PM 토큰 목록이 든다), 확정할 점검 수(`GET /pm/waiting`, 첫 화면의 칩)와 바꾸기(`POST /pm/switch`)는 주인만이다.
struct Pm;

impl Module for Pm {
    fn name(&self) -> &'static str {
        "pm"
    }
    fn title(&self) -> &'static str {
        "PM 연결"
    }
    fn api(&self) -> &'static [&'static str] {
        &["/pm"]
    }
    /// 자기 화면은 없다. 스위치는 옛 화면 봇이 한 일(`/bots`)의 「PM 연결」 카드에 있다. PM 의 화면은 그쪽 저장소에 있다.
    fn screens(&self) -> &'static [&'static str] {
        &[]
    }
    fn read_scope(&self, path: &str) -> &'static str {
        if PM_GETS.contains(&path) { "pm" } else { "owner" }
    }
    fn write_scope(&self, path: &str) -> &'static str {
        if path == PM_RECORD { "pm" } else { "owner" }
    }
    fn door(&self) -> bool {
        true
    }
}

/// pm 범위(PM 토큰)에 열리는 GET 경로. 글자 그대로 같아야 한다. 가릴 태그([`REMOTE_HIDE`])와 가린 영역은 뺀다.
/// `/projects`·`/project` 를 열지 않는 까닭: 그 답에는 노트 본문과 가린 것까지 든다.
pub const PM_GETS: [&str; 3] = ["/pm/projects", "/pm/project", "/pm/timeline"];

/// pm 범위에 열리는 쓰기 하나. 확정한 점검이나 정한 결정을 프로젝트의 작업일지에 한 줄 남긴다.
pub const PM_RECORD: &str = "/pm/record";

/// rondo 범위(론도 토큰)에 열리는 GET 경로. 글자 그대로 같아야 한다. 그 밖은 모두 403 token_scope 다.
/// 두 길 모두 [`RONDO_TAG`] 가 붙은 확인된 기억만 내고, 가릴 태그([`REMOTE_HIDE`])와 가린 영역은 뺀다.
pub const RONDO_GETS: [&str; 2] = ["/brief", "/memories"];

/// 사용자가 론도에 실어도 된다고 표시한 기억의 태그. 론도 쪽 `ENGRAM_MARK` 와 같은 글자다.
pub const RONDO_TAG: &str = "론도";

/// 받은 내역 넣기. ledger_inbox 범위 봇은 이것 하나만 쓴다(장부 읽기·초안은 안 된다).
const LEDGER_INBOX: &str = "/ledger/inbox";

/// 장부 쓰기 중 봇(ledger 범위)이 하는 것. 나머지 장부 쓰기는 모두 owner 다(새 경로를 더하면 owner 가 기본).
const LEDGER_BOT_WRITES: [&str; 4] = ["/ledger/draft", "/ledger/draft/edit", "/ledger/draft/discard", "/ledger/receipt"];

/// 장부 쓰기 중 장부를 맡은 봇(ledger_owner 범위)도 하는 것. 확정과 정리이고, 기록에는 그 봇 이름이 남는다.
/// 여기 없는 장부 쓰기(void·잠금 풀기·이관·다시 하기·자동 확정 취소·영수증 떼기·주체)는 owner 만 한다.
const LEDGER_OWNER_WRITES: [&str; 13] = [
    "/ledger/post",
    "/ledger/review",
    "/ledger/account",
    "/ledger/balance",
    "/ledger/lock",
    "/ledger/opening",
    "/ledger/reclass",
    "/ledger/rule",
    "/ledger/inbox/accept",
    "/ledger/inbox/skip",
    "/ledger/instrument",
    "/ledger/inbox/auto",
    "/ledger/category-map",
];

/// 이 저장소가 아는 모듈 전부.
pub static ALL: [&dyn Module; 7] = [&Manuscript, &Work, &Agent, &Ledger, &Rondo, &Libretto, &Pm];

/// API 경로를 가진 모듈(켜졌는지는 보지 않는다). 코어 경로면 없다.
pub fn api_owner(path: &str) -> Option<&'static dyn Module> {
    ALL.iter().copied().find(|m| m.api().iter().any(|h| under(path, h)))
}

/// 화면 경로를 가진 모듈(켜졌는지는 보지 않는다). 코어 화면이면 없다.
pub fn screen_owner(path: &str) -> Option<&'static dyn Module> {
    ALL.iter().copied().find(|m| m.screens().iter().any(|h| under(path, h)))
}

/// 쓰기 경로가 요구하는 범위. 코어 경로는 write(식단 넣기 [`MEAL_PUT`] 만 meal), 모듈 경로는 [`Module::write_scope`](기본은 work 또는 write).
pub fn write_scope(path: &str) -> &'static str {
    if owner_only(path) {
        return "owner";
    }
    if path == MEAL_PUT {
        return "meal";
    }
    api_owner(path).map_or("write", |m| m.write_scope(path))
}

/// 식단 넣기. 그날 「식단」 노트의 끼니 칸 하나에 먹은 것을 더하기만 한다(지우기·바꾸기 없음). meal 범위 토큰은 이것 하나만 쓴다.
/// write 는 meal 을 품는다(write 는 `POST /daily` 로 같은 칸을 이미 바꿀 수 있다).
pub const MEAL_PUT: &str = "/meal";

/// 코어 경로 가운데 소유자만 쓰는 것. 노트 공유 링크(만들기·다시 내보내기·끊기·목록)는 바깥에 글을 내보내니 봇이 못 한다.
/// 장애 띠 재료(`/band`)는 봇 이름표마다 토큰 만료일을 내니 소유자만 읽는다(새 화면이 주인 토큰으로 읽는다).
const OWNER_ONLY: [&str; 3] = ["/share", "/shares", "/band"];

fn owner_only(path: &str) -> bool {
    OWNER_ONLY.iter().any(|h| under(path, h))
}

/// 읽기 경로가 요구하는 범위. 코어 경로와 [`Module::read_scope`] 를 고치지 않은 모듈은 read 다.
pub fn read_scope(path: &str) -> &'static str {
    if owner_only(path) {
        return "owner";
    }
    read_scope_in(&ALL, path)
}

fn read_scope_in(all: &[&'static dyn Module], path: &str) -> &'static str {
    all.iter().copied().find(|m| m.api().iter().any(|h| under(path, h))).map_or("read", |m| m.read_scope(path))
}

/// 토큰 범위 이름 전부. DB 의 `auth.tokens.scopes` 검사(081)와 `engram-token --scope` 가 같은 목록을 쓴다.
/// owner 는 전부를, write 는 work 를 품는다. ledger 는 owner 만 품는다(write 를 가진 개발봇이 장부를 못 보게).
/// ledger_inbox 도 owner 만 품는다. 이 범위만 가진 봇은 받은 내역 넣기(`POST /ledger/inbox`) 말고는 아무것도 못 한다.
/// ledger_owner 는 ledger 를 품고 owner 만 이것을 품는다. 장부 확정·정리를 맡은 봇의 범위다.
/// meal 은 식단 넣기([`MEAL_PUT`]) 하나만 여는 범위다. owner 와 write 가 품는다. 바깥 앱의 쓰기 토큰에 work 와 같이 준다.
/// remote 는 바깥에서 붙는 읽기 문(`engram-mcp-http`)의 범위다. 혼자만 쓰고, [`REMOTE_GETS`] 일곱 경로만 열리고,
/// 가릴 태그([`REMOTE_HIDE`])가 붙은 글은 안 보인다. 아무것도 품지 않고 아무도 이 범위의 거르기를 타지 않는다.
/// rondo 는 론도 연결([`Rondo`])의 범위다. remote 처럼 혼자만 쓰고 [`RONDO_GETS`] 두 경로만 열리며, 연결 스위치가
/// 닫혀 있으면 그 둘도 404 다. 아무것도 품지 않는다(owner 는 품지만 owner 토큰이 이 범위의 거르기를 타지는 않는다).
/// pm 은 PM 연결([`Pm`])의 범위다. 혼자만 쓰고 [`PM_GETS`] 읽기 셋과 [`PM_RECORD`] 쓰기 하나만 열리며, 스위치가 닫혀 있으면
/// 모두 404 다. 아무것도 품지 않는다.
pub const SCOPES: [&str; 11] =
    ["read", "work", "write", "owner", "ledger", "ledger_inbox", "ledger_owner", "remote", "rondo", "meal", "pm"];

/// remote 범위에 열리는 GET 경로. 글자 그대로 같아야 한다(`/item/versions` 는 아니다).
pub const REMOTE_GETS: [&str; 7] = ["/find", "/item", "/health", "/agenda", "/todos", "/brief", "/work"];

/// remote 범위에 안 보이는 태그.
pub const REMOTE_HIDE: &str = "민감";

/// 토큰 없이 받던 범위(read·work·write)가 아니면 토큰이 꼭 있어야 한다. 강제(`engram_require_token`)를 끈 채로도
/// 토큰 없는 요청이 모듈 전용 범위를 지나가지 못하게 한다.
pub fn needs_token(scope: &str) -> bool {
    !matches!(scope, "read" | "work" | "write")
}

/// `path` 가 `head` 이거나 `head/…` 인지. `/msx` 는 `/ms` 밑이 아니다.
fn under(path: &str, head: &str) -> bool {
    path.strip_prefix(head).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// 켜진 모듈 목록.
#[derive(Clone)]
pub struct Modules {
    on: Vec<&'static dyn Module>,
}

impl Modules {
    pub fn all_on() -> Modules {
        Modules { on: ALL.to_vec() }
    }

    /// 설정 `[modules] enabled` 를 읽는다. 둘째 값은 남길 경고 줄이다(모르는 이름, 틀린 모양).
    pub fn from_config(raw: &toml::Table) -> (Modules, Vec<String>) {
        let Some(table) = raw.get("modules") else { return (Modules::all_on(), Vec::new()) };
        let Some(table) = table.as_table() else {
            return (Modules::all_on(), vec!["modules 설정이 표가 아니라서 모두 켰어요".to_owned()]);
        };
        let Some(enabled) = table.get("enabled") else { return (Modules::all_on(), Vec::new()) };
        let Some(names) = enabled.as_array() else {
            return (Modules::all_on(), vec!["modules.enabled 가 목록이 아니라서 모두 켰어요".to_owned()]);
        };
        let mut warn = Vec::new();
        let mut on = Vec::new();
        for n in names {
            match n.as_str().and_then(|n| ALL.iter().find(|m| m.name() == n)) {
                Some(m) if !on.iter().any(|o: &&dyn Module| o.name() == m.name()) => on.push(*m),
                Some(_) => {}
                None => warn.push(format!("modules.enabled 의 모르는 모듈을 뺐어요 {n}")),
            }
        }
        // 차례는 설정이 아니라 ALL 을 따른다
        on.sort_by_key(|m| ALL.iter().position(|a| a.name() == m.name()));
        (Modules { on }, warn)
    }

    /// 이 실행 파일에 빌드된 모듈(cargo feature)만 남긴다. 둘째 값은 설정이 켰는데 빌드에 없어 뺀 이름이다.
    /// 빌드에 없는 모듈은 경로도 화면도 없으니 꺼진 모듈과 똑같이 404 이고 메뉴에서 빠진다.
    pub fn only(self, built: &[&str]) -> (Modules, Vec<&'static str>) {
        let (on, gone): (Vec<_>, Vec<_>) = self.on.into_iter().partition(|m| built.contains(&m.name()));
        (Modules { on }, gone.into_iter().map(|m| m.name()).collect())
    }

    pub fn is_on(&self, name: &str) -> bool {
        self.on.iter().any(|m| m.name() == name)
    }

    /// 켜진 모듈 이름, ALL 차례.
    pub fn names(&self) -> Vec<&'static str> {
        self.on.iter().map(|m| m.name()).collect()
    }

    fn off(&self) -> impl Iterator<Item = &'static dyn Module> + '_ {
        ALL.iter().copied().filter(|m| !self.is_on(m.name()))
    }

    /// 꺼진 모듈의 API 경로인지.
    pub fn api_off(&self, path: &str) -> bool {
        self.off().any(|m| m.api().iter().any(|h| under(path, h)))
    }

    /// 꺼진 모듈의 화면 경로인지.
    pub fn screen_off(&self, path: &str) -> bool {
        self.off().any(|m| m.screens().iter().any(|h| under(path, h)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> (Modules, Vec<String>) {
        Modules::from_config(&text.parse().unwrap())
    }

    #[test]
    fn missing_means_all_on() {
        for text in ["", "[modules]\n", "x = 1\n"] {
            let (m, warn) = of(text);
            assert_eq!(m.names(), ["manuscript", "work", "agent", "ledger", "rondo", "libretto", "pm"], "{text:?}");
            assert!(warn.is_empty());
            assert!(!m.api_off("/ms/tree") && !m.screen_off("/write"));
        }
    }

    #[test]
    fn only_built_modules_stay_on() {
        let (m, gone) = Modules::all_on().only(&["work"]);
        assert_eq!(m.names(), ["work"]);
        assert_eq!(gone, ["manuscript", "agent", "ledger", "rondo", "libretto", "pm"]);
        assert!(m.api_off("/ms/tree") && m.screen_off("/ai") && !m.api_off("/work/now"));
        let (m, gone) = of("[modules]\nenabled = [\"agent\"]\n").0.only(&["manuscript", "work", "agent"]);
        assert_eq!((m.names(), gone), (vec!["agent"], vec![]), "설정이 끈 모듈은 빌드에 있어도 꺼진 채");
    }

    #[test]
    fn listed_only() {
        let (m, warn) = of("[modules]\nenabled = [\"work\"]\n");
        assert!(warn.is_empty());
        assert_eq!(m.names(), ["work"]);
        assert!(m.api_off("/ms") && m.api_off("/ms/proposal") && m.screen_off("/write") && m.screen_off("/write/12/export"));
        assert!(!m.api_off("/msx") && !m.api_off("/work/post") && !m.screen_off("/writer") && !m.screen_off("/dev"));
        assert!(!m.api_off("/item") && !m.screen_off("/"));
    }

    #[test]
    fn empty_list_turns_all_off() {
        let (m, _) = of("[modules]\nenabled = []\n");
        assert!(m.names().is_empty());
        assert!(m.api_off("/work") && m.api_off("/ms/tree") && m.api_off("/agent/assign") && m.screen_off("/dev") && m.screen_off("/ai"));
        assert!(!m.api_off("/health") && !m.api_off("/find"));
    }

    #[test]
    fn unknown_and_bad_shapes_warn() {
        let (m, warn) = of("[modules]\nenabled = [\"work\", \"nope\", 3, \"work\"]\n");
        assert_eq!(m.names(), ["work"]);
        assert_eq!(warn.len(), 2);
        let (m, warn) = of("[modules]\nenabled = \"work\"\n");
        assert_eq!(m.names(), ["manuscript", "work", "agent", "ledger", "rondo", "libretto", "pm"]);
        assert_eq!(warn.len(), 1);
        let (m, warn) = of("modules = 1\n");
        assert_eq!(m.names(), ["manuscript", "work", "agent", "ledger", "rondo", "libretto", "pm"]);
        assert_eq!(warn.len(), 1);
    }

    #[test]
    fn owners_and_write_scope() {
        assert_eq!(api_owner("/ms/tree").map(|m| m.name()), Some("manuscript"));
        assert_eq!(api_owner("/work").map(|m| m.name()), Some("work"));
        assert_eq!(api_owner("/agent/spend").map(|m| m.name()), Some("agent"));
        assert!(api_owner("/item").is_none() && api_owner("/msx").is_none());
        assert_eq!(write_scope("/work/post"), "work");
        assert_eq!(write_scope("/ms/proposal"), "work");
        assert_eq!(write_scope("/ms/findings"), "work");
        assert_eq!(write_scope("/ms/proposal/accept"), "write");
        assert_eq!(write_scope("/ms/finding/set"), "write");
        assert_eq!(write_scope("/agent/assign"), "write");
        assert_eq!(write_scope("/capture"), "write");
        assert_eq!((write_scope("/meal"), read_scope("/meal")), ("meal", "read"));
        assert_eq!(write_scope("/meal/x"), "write");
        assert!(needs_token("meal") && SCOPES.contains(&"meal"));
        assert_eq!(screen_owner("/write/5").map(|m| m.name()), Some("manuscript"));
        assert_eq!(screen_owner("/dev").map(|m| m.name()), Some("work"));
        assert_eq!(screen_owner("/ai").map(|m| m.name()), Some("agent"));
        assert!(screen_owner("/dev.json").is_none() && screen_owner("/writer").is_none() && screen_owner("/").is_none());
    }

    /// 장부처럼 자기 읽기 범위를 가진 모듈. L0 에는 그런 모듈이 아직 없어 시험 안에서만 만든다.
    struct Private;

    impl Module for Private {
        fn name(&self) -> &'static str {
            "private"
        }
        fn title(&self) -> &'static str {
            "비공개"
        }
        fn api(&self) -> &'static [&'static str] {
            &["/private"]
        }
        fn screens(&self) -> &'static [&'static str] {
            &["/private"]
        }
        fn read_scope(&self, _path: &str) -> &'static str {
            "ledger"
        }
    }

    #[test]
    fn read_scope_follows_the_module() {
        let all: [&'static dyn Module; 4] = [&Manuscript, &Work, &Agent, &Private];
        assert_eq!(read_scope_in(&all, "/private"), "ledger");
        assert_eq!(read_scope_in(&all, "/private/txn"), "ledger");
        for p in ["/privatex", "/items", "/file", "/find", "/health", "/ms/tree", "/work/overview", "/agent/runs"] {
            assert_eq!(read_scope_in(&all, p), "read", "{p}");
        }
        // 장부와 바깥 연결(론도, 리베레토, PM) 말고는 모두 read 다(봇의 read 토큰이 하던 읽기가 그대로 된다)
        for m in ALL.iter().filter(|m| !matches!(m.name(), "ledger" | "rondo" | "libretto" | "pm")) {
            for h in m.api() {
                assert_eq!(read_scope(h), "read", "{}", m.name());
                assert_eq!(read_scope(&format!("{h}/x")), "read", "{}", m.name());
            }
        }
        assert!(needs_token("ledger") && needs_token("owner"));
        assert!(!needs_token("read") && !needs_token("work") && !needs_token("write"));
    }

    #[test]
    fn ledger_scopes() {
        assert_eq!(read_scope("/ledger"), "ledger");
        assert_eq!(read_scope("/ledger/txns"), "ledger");
        assert_eq!(read_scope("/ledgerx"), "read");
        for p in LEDGER_BOT_WRITES {
            assert_eq!(write_scope(p), "ledger", "{p}");
        }
        for p in LEDGER_OWNER_WRITES {
            assert_eq!(write_scope(p), "ledger_owner", "{p}");
        }
        for p in [
            "/ledger/void",
            "/ledger/unlock",
            "/ledger/migrate",
            "/ledger/receipt/drop",
            "/ledger/entity",
            "/ledger/new",
            "/ledger/redo",
            "/ledger/inbox/undo",
        ] {
            assert_eq!(write_scope(p), "owner", "{p}");
        }
        // 받은 내역: 넣기만 ledger_inbox, 보기는 소유자와 장부를 맡은 봇
        assert_eq!((write_scope("/ledger/inbox"), read_scope("/ledger/inbox")), ("ledger_inbox", "ledger_owner"));
        assert!(needs_token("ledger_owner"));
        assert!(needs_token("ledger_inbox"));
        assert!(needs_token(read_scope("/ledger/txns")) && needs_token(write_scope("/ledger/draft")));
        assert_eq!(screen_owner("/ledger/review").map(|m| m.name()), Some("ledger"));
    }

    #[test]
    fn share_paths_are_owner_only() {
        for p in ["/share", "/share/refresh", "/share/auto", "/share/revoke", "/shares", "/band"] {
            assert_eq!((write_scope(p), read_scope(p)), ("owner", "owner"), "{p}");
        }
        assert!(needs_token(write_scope("/share")));
        for p in ["/sharex", "/s", "/item", "/image", "/bands"] {
            assert_eq!((write_scope(p), read_scope(p)), ("write", "read"), "{p}");
        }
    }

    #[test]
    fn rondo_is_a_door_only_the_owner_switches() {
        assert_eq!(api_owner("/rondo").map(|m| m.name()), Some("rondo"));
        assert_eq!(api_owner("/rondo/switch").map(|m| m.name()), Some("rondo"));
        assert!(api_owner("/rondox").is_none());
        assert_eq!((read_scope("/rondo"), write_scope("/rondo/switch")), ("owner", "owner"));
        assert!(needs_token(read_scope("/rondo")) && needs_token(write_scope("/rondo/switch")));
        let doors: Vec<&str> = ALL.iter().filter(|m| m.door()).map(|m| m.name()).collect();
        assert_eq!(doors, ["rondo", "libretto", "pm"]);
        // 론도 토큰이 읽는 두 길은 코어 경로다(모듈이 꺼져도 다른 봇은 그대로 읽는다)
        assert!(RONDO_GETS.iter().all(|p| api_owner(p).is_none()));
        assert!(SCOPES.contains(&"rondo"));
        let (m, _) = of("[modules]\nenabled = [\"work\"]\n");
        assert!(m.api_off("/rondo") && m.api_off("/rondo/switch") && !m.api_off("/brief"));
    }

    #[test]
    fn libretto_is_owner_only() {
        for p in ["/libretto", "/libretto/preview", "/libretto/sends", "/libretto/send", "/libretto/resends"] {
            assert_eq!(api_owner(p).map(|m| m.name()), Some("libretto"), "{p}");
            assert_eq!(read_scope(p), "owner", "{p}");
        }
        for p in ["/libretto/switch", "/libretto/send", "/libretto/again", "/libretto/cancel", "/libretto/skip"] {
            assert_eq!(write_scope(p), "owner", "{p}");
            assert!(needs_token(write_scope(p)), "{p}");
        }
        assert!(api_owner("/librettox").is_none());
        // 리베레토가 엔그램을 부르는 토큰 범위는 없다
        assert!(!SCOPES.contains(&"libretto"));
        let (m, _) = of("[modules]\nenabled = [\"rondo\"]\n");
        assert!(m.api_off("/libretto/send") && !m.api_off("/rondo"));
    }

    #[test]
    fn pm_opens_three_paths_and_keeps_the_rest_for_the_owner() {
        for p in PM_GETS {
            assert_eq!((api_owner(p).map(|m| m.name()), read_scope(p), write_scope(p)), (Some("pm"), "pm", "owner"), "{p}");
        }
        assert_eq!((read_scope(PM_RECORD), write_scope(PM_RECORD)), ("owner", "pm"));
        for p in ["/pm", "/pm/waiting", "/pm/switch", "/pm/projects/", "/pm/new"] {
            assert_eq!((read_scope(p), write_scope(p)), ("owner", "owner"), "{p}");
        }
        assert!(api_owner("/pmx").is_none());
        assert!(needs_token("pm") && SCOPES.contains(&"pm"));
        let (m, _) = of("[modules]\nenabled = [\"work\"]\n");
        assert!(m.api_off("/pm/projects") && m.api_off("/pm/record") && !m.api_off("/projects"));
    }

    #[test]
    fn order_follows_all() {
        let (m, _) = of("[modules]\nenabled = [\"work\", \"manuscript\"]\n");
        assert_eq!(m.names(), ["manuscript", "work"]);
    }
}
