//! 동작 표. 화면의 모든 쓰기는 이 표에 한 줄씩 있고, 경로도 이 표에서만 만든다.
//! 누가 할 수 있는지는 서버가 본다: 사람만인 동작에 봇 토큰이 오면 403 이다. 화면에서 단추를 숨기는 것으로 막지 않는다.
//! .md 와 .json 은 사람만인 동작까지 모두 싣고 `who` 로 누가 하는지 알린다. 봇이 읽고 사람에게 부탁할 수 있게 한다.

use std::sync::Arc;

use axum::Extension;
use axum::Router;
use axum::extract::{Request, State};
use axum::response::Response;
use axum::routing::{MethodFilter, on};

use crate::Web;
use crate::format::Format;
use crate::guard::{Caller, Door, same_origin_write};
use crate::views::refuse;
use crate::words;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Method {
    Post,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Post => "POST",
            Method::Delete => "DELETE",
        }
    }
}

/// 누가 하는가.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// 사람만. 봇 토큰이면 403 human_only.
    Human,
    /// 사람과 봇.
    Both,
    /// 봇만(제안하기). 사람이면 403 bot_only.
    Bot,
}

impl Who {
    pub fn names(self) -> &'static [&'static str] {
        match self {
            Who::Human => &["human"],
            Who::Both => &["human", "bot"],
            Who::Bot => &["bot"],
        }
    }
}

/// 봇이 할 때 붙는 조건. 처리기가 생길 때 그 처리기가 지킨다. 지금은 .md·.json 에 알리기만 한다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotLimit {
    None,
    /// 노트 본문은 고치지 못하고 여백 제안으로 남긴다.
    NoNoteBody,
    /// 봇은 하지 못하고 제안만 한다.
    SuggestOnly,
    /// 봇은 자기가 한 묶음만.
    OwnOnly,
}

impl BotLimit {
    pub fn code(self) -> Option<&'static str> {
        match self {
            BotLimit::None => None,
            BotLimit::NoNoteBody => Some("no_note_body"),
            BotLimit::SuggestOnly => Some("suggest_only"),
            BotLimit::OwnOnly => Some("own_only"),
        }
    }
}

#[derive(Debug)]
pub struct Action {
    pub name: &'static str,
    pub method: Method,
    /// axum 경로 모양(`{id}`).
    pub path: &'static str,
    pub who: Who,
    pub limit: BotLimit,
    /// 단추 글자(`words`).
    pub label: &'static str,
    /// 처리기가 있는가. 없으면 501 not_built 이다(검사는 그 앞에서 다 한다).
    pub ready: bool,
}

impl Action {
    /// `{이름}` 자리를 값으로 채운 경로. 값은 글자·숫자·`-`·`_` 만 받는다(경로를 꾸미지 못하게).
    pub fn path_with(&self, values: &[&str]) -> Option<String> {
        let mut out = String::new();
        let mut rest = self.path;
        let mut vals = values.iter();
        while let Some(open) = rest.find('{') {
            let close = rest[open..].find('}')? + open;
            let v = vals.next()?;
            if v.is_empty() || !v.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
                return None;
            }
            out.push_str(&rest[..open]);
            out.push_str(v);
            rest = &rest[close + 1..];
        }
        vals.next().is_none().then(|| out + rest)
    }
}

const fn act(name: &'static str, method: Method, path: &'static str, who: Who, limit: BotLimit, label: &'static str) -> Action {
    Action { name, method, path, who, limit, label, ready: false }
}

/// 처리기가 있는 동작(`write` 모듈).
const fn built(mut a: Action) -> Action {
    a.ready = true;
    a
}

use BotLimit as L;
use Method::{Delete, Post};

/// 화면 설계 정리의 동작 표 그대로. 바꾸면 시험(`actions_table_matches_design`)도 바꾼다.
pub const ACTIONS: &[Action] = &[
    built(act("write", Post, "/items", Who::Both, L::None, words::ACT_WRITE)),
    built(act("edit", Post, "/items/{id}", Who::Both, L::NoNoteBody, words::ACT_EDIT)),
    // 별에 붙이기·떼기·옮기기는 사람만 한다(봇은 제안만, 2026-12-26). 항목 화면에서는 붙은 별을 골라 떼거나 옮긴다
    act("star_add", Post, "/items/{id}/stars", Who::Human, L::SuggestOnly, words::ACT_STAR_ADD),
    built(act("star_move", Post, "/items/{id}/stars/fix", Who::Human, L::SuggestOnly, words::ACT_STAR_MOVE)),
    act("star_make", Post, "/about", Who::Human, L::SuggestOnly, words::ACT_STAR_MAKE),
    built(act("star_merge", Post, "/about/{star}/merge", Who::Human, L::SuggestOnly, words::ACT_STAR_MERGE)),
    // 별 판에서 노트 떼기·옮기기와 이름 바꾸기. `{star}` 는 별 번호다
    built(act("star_fix", Post, "/about/{star}/fix", Who::Human, L::SuggestOnly, words::ACT_STAR_FIX)),
    built(act("star_rename", Post, "/about/{star}/rename", Who::Human, L::SuggestOnly, words::ACT_STAR_RENAME)),
    act("star_delete", Delete, "/about/{star}", Who::Human, L::SuggestOnly, words::ACT_STAR_DELETE),
    act("star_pin", Post, "/about/{star}/pin", Who::Human, L::None, words::ACT_STAR_PIN),
    act("star_unpin", Delete, "/about/{star}/pin", Who::Human, L::None, words::ACT_STAR_UNPIN),
    // 별 나누기와 권하기 넘기기. `{star}` 는 별 번호다(이름은 주소 값으로 받지 않는다). 봇은 나누기 제안만 남긴다
    built(act("star_split", Post, "/about/{star}/split", Who::Human, L::SuggestOnly, words::ACT_STAR_SPLIT)),
    built(act("star_skip", Post, "/about/{star}/split/skip", Who::Human, L::None, words::ACT_STAR_SKIP)),
    built(act("task_done", Post, "/tasks/{id}/done", Who::Both, L::None, words::ACT_TASK_DONE)),
    built(act("task_drop", Post, "/tasks/{id}/drop", Who::Both, L::None, words::ACT_TASK_DROP)),
    // 끝낸 할 일과 그만둔 할 일을 다시 연다. 반복 할 일의 다음 차례는 그대로 둔다
    built(act("task_reopen", Post, "/tasks/{id}/reopen", Who::Both, L::None, words::ACT_TASK_REOPEN)),
    // 노트, 기록, 일정을 휴지통으로 보내고(cancelled) 되살린다. 사람만 한다
    built(act("item_trash", Post, "/items/{id}/trash", Who::Human, L::None, words::ACT_ITEM_TRASH)),
    built(act("item_restore", Post, "/items/{id}/restore", Who::Human, L::None, words::ACT_ITEM_RESTORE)),
    // 노트 손보기(2026-12-28 옛 화면에서 옮김). 새 노트, 본문을 옛 판으로 되돌리기(`{v}` 는 판), 그림과 파일 올리기, 태그 정리.
    // 모두 사람만 한다(봇은 노트 본문을 고치지 않고, 태그 정리는 API 도 주인만 받는다). `file_add` 는 올리기만 하고 본문에 넣을
    // 글(`![그림](/img/N)`)을 돌려준다(고치는 칸의 붙여넣기, 끌어다 놓기). `item_file` 은 올린 뒤 본문 끝에 넣는다(스크립트 없이 된다)
    built(act("note_new", Post, "/notes/new", Who::Human, L::None, words::ACT_NOTE_NEW)),
    // 노트 파일 가져오기(2026-12-29): .md, .txt 여러 개를 노트로(multipart, 결과를 그 자리에서 그린다)
    built(act("note_import", Post, "/notes/import", Who::Human, L::None, words::ACT_NOTE_IMPORT)),
    built(act("version_restore", Post, "/items/{id}/versions/{v}/restore", Who::Human, L::None, words::ACT_VERSION_RESTORE)),
    built(act("file_add", Post, "/files", Who::Human, L::None, words::ACT_FILE_ADD)),
    built(act("item_file", Post, "/items/{id}/files", Who::Human, L::None, words::ACT_ITEM_FILE)),
    built(act("tag_change", Post, "/tags/change", Who::Human, L::None, words::ACT_TAG_CHANGE)),
    built(act("tag_undo", Post, "/tags/ops/{op}/undo", Who::Human, L::None, words::ACT_TAG_UNDO)),
    // 기억 제안 받아들이기(확인필요 떼기, 칸 m = `<번호>-<판>` 여럿)와 비슷한 확인한 기억을 대체하며 받아들이기(칸 v, to).
    // 주인만 한다(DB core.memory_confirm 도 막는다). 봇은 기억을 제안으로만 남긴다
    built(act("memory_confirm", Post, "/memory/confirm", Who::Human, L::None, words::ACT_ACCEPT)),
    built(act("memory_replace", Post, "/memory/{id}/replace", Who::Human, L::None, words::MEM_REPLACE)),
    // 앞일(depends_on)과 함께하는 사람, 장소(with) 잇기와 떼기. `{link}` 는 연결 번호다
    built(act("link_add", Post, "/items/{id}/links", Who::Both, L::None, words::ACT_LINK_ADD)),
    built(act("link_remove", Post, "/items/{id}/links/{link}/remove", Who::Both, L::None, words::ACT_LINK_REMOVE)),
    // 반복 일정의 한 회차(2026-12-28 옛 화면 달력에서 옮김). `{day}` 는 그 회차가 시작하는 날(`YYYY-MM-DD`)이다.
    // 이 날만 빼기와 되살리기는 규칙의 뺀 날(skip)을 바꾸고, 이 날만 고치기는 그 회차와 같은 한 번짜리 일정을 만든 뒤 그 날을 뺀다
    built(act("event_skip", Post, "/items/{id}/days/{day}/skip", Who::Both, L::None, words::ACT_EVENT_SKIP)),
    built(act("event_unskip", Post, "/items/{id}/days/{day}/unskip", Who::Both, L::None, words::ACT_EVENT_UNSKIP)),
    built(act("event_detach", Post, "/items/{id}/days/{day}/detach", Who::Both, L::None, words::ACT_EVENT_DETACH)),
    // 일정에 할 일 달기: 할 일을 만들고(칸 text, 날짜 칸 day) 그 일정에 잇는다(related). 일정을 옮기거나 지워도 할 일은 그대로다
    built(act("task_attach", Post, "/items/{id}/tasks", Who::Both, L::None, words::ACT_TASK_ATTACH)),
    // 회계(모듈 ledger, 주인만, 2026-12-28). `{row}` 는 받은 줄 `<가져오기>-<줄>`, `{run}` 은 한 번에 확정한 묶음, `{month}` 는 `YYYY-MM`
    built(act("ledger_auto", Post, "/ledger/inbox/auto", Who::Human, L::None, words::LG_ACT_AUTO)),
    built(act("ledger_accept", Post, "/ledger/inbox/{row}/accept", Who::Human, L::None, words::LG_ACT_ACCEPT)),
    built(act("ledger_same", Post, "/ledger/inbox/{row}/same", Who::Human, L::None, words::LG_ACT_SAME)),
    built(act("ledger_skip", Post, "/ledger/inbox/{row}/skip", Who::Human, L::None, words::LG_ACT_SKIP)),
    built(act("ledger_instrument", Post, "/ledger/inbox/instrument", Who::Human, L::None, words::LG_ACT_LINK)),
    built(act("ledger_map", Post, "/ledger/inbox/map", Who::Human, L::None, words::LG_ACT_LINK)),
    built(act("ledger_undo", Post, "/ledger/runs/{run}/undo", Who::Human, L::None, words::LG_ACT_UNDO)),
    built(act("ledger_lock", Post, "/ledger/months/{month}/lock", Who::Human, L::None, words::LG_ACT_LOCK)),
    built(act("ledger_unlock", Post, "/ledger/months/{month}/unlock", Who::Human, L::None, words::LG_ACT_UNLOCK)),
    // 회계 둘째 묶음(2026-12-28): 검토, 거래 하나, 영수증, 잔액. `{id}` 는 거래 번호, `{file}` 은 붙인 파일 번호다.
    // 묶음 거래와 확정할 임시 저장, 계정 코드(점이 있다)는 주소 대신 칸으로 받는다
    built(act("ledger_post", Post, "/ledger/review/post", Who::Human, L::None, words::LG_ACT_POST)),
    built(act("ledger_discard", Post, "/ledger/txn/{id}/discard", Who::Human, L::None, words::LG_ACT_DISCARD)),
    built(act("ledger_review", Post, "/ledger/txn/{id}/review", Who::Human, L::None, words::LG_ACT_CONFIRM)),
    built(act("ledger_reclass", Post, "/ledger/review/reclass", Who::Human, L::None, words::LG_ACT_RECLASS)),
    built(act("ledger_confirm", Post, "/ledger/review/confirm", Who::Human, L::None, words::LG_ACT_CONFIRM)),
    built(act("ledger_unverified", Post, "/ledger/review/unverified", Who::Human, L::None, words::LG_ACT_UNVERIFIED)),
    built(act("ledger_rule_drop", Post, "/ledger/rules/drop", Who::Human, L::None, words::LG_ACT_RULE_DROP)),
    built(act("ledger_redo", Post, "/ledger/txn/{id}/redo", Who::Human, L::None, words::LG_ACT_REDO)),
    built(act("ledger_void", Post, "/ledger/txn/{id}/void", Who::Human, L::None, words::LG_ACT_VOID)),
    built(act("ledger_receipt", Post, "/ledger/txn/{id}/receipts", Who::Human, L::None, words::LG_ACT_RECEIPT)),
    built(act("ledger_receipt_drop", Post, "/ledger/txn/{id}/receipts/{file}/drop", Who::Human, L::None, words::LG_ACT_RECEIPT_DROP)),
    built(act("ledger_opening", Post, "/ledger/balances/fix", Who::Human, L::None, words::LG_ACT_OPENING)),
    // 원고(모듈 manuscript, 사람만, 2026-12-28 옛 화면 /write 에서 옮김). `{book}` 은 원고, `{id}` 는 그 안의 글이다.
    // 새 글(장면, 장, 회차), 옮기기(칸 to = `<부모>-<이 글 앞|end>`), 고치기(제목, 줄거리, 진행, 원고에 넣기, 본문). 지우기는 없다
    built(act("ms_add", Post, "/write/{book}/add", Who::Human, L::None, words::MS_ACT_ADD)),
    built(act("ms_move", Post, "/write/{book}/{id}/move", Who::Human, L::None, words::MS_ACT_MOVE)),
    built(act("ms_save", Post, "/write/{book}/{id}", Who::Human, L::None, words::MS_ACT_SAVE)),
    built(act("ms_sheets", Post, "/write/{book}/{id}/sheets", Who::Human, L::None, words::MS_ACT_SAVE)),
    built(act("ms_shelves", Post, "/write/{book}/shelves", Who::Human, L::None, words::MS_ACT_SAVE)),
    built(act("ms_sheet_add", Post, "/write/{book}/sheets/add", Who::Human, L::None, words::MS_ACT_ADD)),
    // 원고 스냅샷(2026-12-29 옛 화면 스냅샷 칸에서 옮김). `{snap}` 은 그 글의 스냅샷이다. 지금 글 저장(칸 label), 이름 바꾸기(칸 label),
    // 되돌리기(칸 v = 읽은 판, API 가 지금 글을 스냅샷으로 먼저 남긴다). 스냅샷 지우기는 없다
    built(act("ms_snap", Post, "/write/{book}/{id}/snapshots", Who::Human, L::None, words::MS_ACT_SNAP)),
    built(act("ms_snap_name", Post, "/write/{book}/{id}/snapshots/{snap}/name", Who::Human, L::None, words::MS_ACT_SNAP_NAME)),
    built(act("ms_restore", Post, "/write/{book}/{id}/snapshots/{snap}/restore", Who::Human, L::None, words::MS_ACT_RESTORE)),
    // 회계 셋째 묶음(2026-12-28): 내역 손으로 넣기. 칸 draft=1 이면 임시 저장만, 아니면 넣고 바로 확정한다
    built(act("ledger_add", Post, "/ledger/txns/add", Who::Human, L::None, words::LG_ACT_ADD)),
    // 회계 넷째 묶음(2026-12-29): 계정 추가, 고치기(칸 code), 보관과 보관 해제(칸 code, keep), 개인/사업 추가, 시작 세트.
    // 계정과 개인/사업은 지우지 않는다(옛 화면과 같다)
    built(act("ledger_account_add", Post, "/ledger/accounts/add", Who::Human, L::None, words::LG_ACT_ACCOUNT_ADD)),
    built(act("ledger_account_save", Post, "/ledger/accounts/save", Who::Human, L::None, words::LG_ACT_SAVE)),
    built(act("ledger_account_keep", Post, "/ledger/accounts/keep", Who::Human, L::None, words::LG_ACT_KEEP)),
    built(act("ledger_entity_add", Post, "/ledger/entities/add", Who::Human, L::None, words::LG_ACT_ACCOUNT_ADD)),
    built(act("ledger_starter", Post, "/ledger/accounts/starter", Who::Human, L::None, words::LG_ACT_STARTER)),
    // 노트 틀(2026-12-29 옛 화면 /types 에서 옮김): 새 틀, 칸 추가, 선택지 추가, 보이는 이름 바꾸기, 본문 틀. 틀 이름은 칸 type 으로
    // 보낸다(이름이 주소 조각에 맞지 않을 수 있다). 칸 지우기, 종류 바꾸기, 틀 지우기는 없다
    built(act("type_new", Post, "/types", Who::Human, L::None, words::ACT_TYPE_NEW)),
    built(act("type_prop", Post, "/types/set/props", Who::Human, L::None, words::ACT_TYPE_PROP)),
    built(act("type_option", Post, "/types/set/options", Who::Human, L::None, words::ACT_TYPE_OPTION)),
    built(act("type_label", Post, "/types/set/labels", Who::Human, L::None, words::ACT_TYPE_LABEL)),
    built(act("type_body", Post, "/types/set/body", Who::Human, L::None, words::ACT_TYPE_BODY)),
    // 루틴(옛 화면 /routines 에서 옮김). 화면은 별자리 안 `/about/_routines`, 쓰기는 옛 주소 아래다. 지우기는 없다(되살릴 수 없다)
    built(act("routine_check", Post, "/routines/check", Who::Human, L::None, words::ACT_RT_CHECK)),
    built(act("routine_add", Post, "/routines/add", Who::Human, L::None, words::ACT_RT_ADD)),
    built(act("routine_set", Post, "/routines/set", Who::Human, L::None, words::ACT_RT_SET)),
    built(act("routine_pause", Post, "/routines/pause", Who::Human, L::None, words::ACT_RT_PAUSE)),
    built(act("routine_resume", Post, "/routines/resume", Who::Human, L::None, words::ACT_RT_RESUME)),
    // 프로젝트(2026-12-29 옛 화면 「분류」와 프로젝트 페이지에서 옮김). 만들기, 고치기(이름, 상태, 마감, 별, 저장소, 요약),
    // 작업일지 남기기, 단계 바꾸기(칸 to = hold, finish, resume), 검토 카드의 계속(작업일지에 한 줄). 지우기는 없다(되살릴 수 없다)
    built(act("project_new", Post, "/projects", Who::Human, L::None, words::ACT_PJ_NEW)),
    built(act("project_set", Post, "/projects/{id}", Who::Human, L::None, words::ACT_PJ_SET)),
    built(act("project_log", Post, "/projects/{id}/log", Who::Human, L::None, words::ACT_PJ_LOG)),
    built(act("project_stage", Post, "/projects/{id}/stage", Who::Human, L::None, words::ACT_PJ_STAGE)),
    built(act("project_keep", Post, "/projects/{id}/keep", Who::Human, L::None, words::ACT_PJ_KEEP)),
    // 사람과 장소(2026-12-29 옛 화면 「사람과 장소」와 사람, 장소 페이지에서 옮김). 만들기, 고치기(이름, 상태, 소속, 메모),
    // 보관 바꾸기(칸 to = keep, live). 지우기는 없다(되살릴 수 없다)
    built(act("who_new", Post, "/people", Who::Human, L::None, words::ACT_WHO_NEW)),
    built(act("who_set", Post, "/people/{id}", Who::Human, L::None, words::ACT_WHO_SET)),
    built(act("who_stage", Post, "/people/{id}/stage", Who::Human, L::None, words::ACT_WHO_STAGE)),
    act("delegate", Post, "/delegations", Who::Human, L::None, words::ACT_DELEGATE),
    built(act("propose", Post, "/proposals", Who::Bot, L::None, words::ACT_PROPOSE)),
    built(act("accept", Post, "/proposals/{id}/accept", Who::Human, L::None, words::ACT_ACCEPT)),
    built(act("reject", Post, "/proposals/{id}/reject", Who::Human, L::None, words::ACT_REJECT)),
    built(act("later", Post, "/proposals/{id}/later", Who::Human, L::None, words::ACT_LATER)),
    built(act("revert_change", Post, "/changes/{id}/revert", Who::Both, L::OwnOnly, words::ACT_REVERT)),
    built(act("revert_set", Post, "/sets/{id}/revert", Who::Both, L::OwnOnly, words::ACT_REVERT_SET)),
    act("bot_trust", Post, "/bots/{bot}/trust", Who::Human, L::None, words::ACT_BOT_TRUST),
    built(act("module", Post, "/modules/{name}", Who::Human, L::None, words::ACT_MODULE)),
    // 리베레토로 보내기(주인만, 2026-12-27). `{id}` 는 보내기에서 노트 번호, 다시 보내기와 취소에서 보낸 줄 번호다
    built(act("libretto_send", Post, "/modules/libretto/send/{id}", Who::Human, L::None, words::LIB_SEND)),
    built(act("libretto_skip", Post, "/modules/libretto/send/{id}/skip", Who::Human, L::None, words::LIB_SKIP)),
    built(act("libretto_again", Post, "/modules/libretto/sends/{id}/again", Who::Human, L::None, words::LIB_AGAIN)),
    built(act("libretto_cancel", Post, "/modules/libretto/sends/{id}/cancel", Who::Human, L::None, words::LIB_CANCEL)),
];

pub fn find(name: &str) -> &'static Action {
    ACTIONS.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("동작 표에 {name} 이 없음"))
}

/// 할 수 있는가. 거절이면 (코드, 까닭)이다. 처리기가 있는지 보기 전에 본다.
/// 사람 쪽 쓰기는 사람 기기(`Caller::Human`)만이고 그 화면이 낸 양식이어야 한다(Origin). 이 맥 안에서 토큰 없이 온 것과
/// 확인하지 못한 기기는 보기만이다. 봇은 토큰으로 오고, 토큰의 범위는 API 가 다시 본다.
pub fn gate(action: &Action, who: &Caller, door: Door, headers: &axum::http::HeaderMap) -> Result<(), (u16, &'static str)> {
    match (action.who, who) {
        (Who::Human, Caller::Bot { .. }) => return Err((403, "human_only")),
        (Who::Bot, c) if !c.is_bot() => return Err((403, "bot_only")),
        _ => {}
    }
    match who {
        Caller::Bot { .. } => Ok(()),
        Caller::Human { .. } if same_origin_write(headers, door) => Ok(()),
        Caller::Human { .. } => Err((403, "bad_origin")),
        other => Err((403, other.read_only().unwrap_or("local_read_only"))),
    }
}

async fn run(
    State(web): State<Arc<Web>>,
    Extension(who): Extension<Caller>,
    Extension(door): Extension<Door>,
    action: &'static Action,
    req: Request,
) -> Response {
    let path = req.uri().path().to_owned();
    if let Err((code, why)) = gate(action, &who, door, req.headers()) {
        return refuse(&web, &path, req.headers(), code, why);
    }
    let fmt = Format::pick(&path, req.headers()).0;
    if !action.ready {
        return crate::views::not_built(&web, action, fmt);
    }
    crate::write::run(&web, &who, action, &path, req, fmt).await
}

/// 경로에서 `{이름}` 자리의 값들. 표의 모양과 맞지 않으면 없다.
pub fn params(pattern: &str, path: &str) -> Option<Vec<String>> {
    let (p, q): (Vec<&str>, Vec<&str>) = (pattern.split('/').collect(), path.split('/').collect());
    if p.len() != q.len() {
        return None;
    }
    let mut out = Vec::new();
    for (a, b) in p.iter().zip(&q) {
        if a.starts_with('{') && a.ends_with('}') {
            out.push((*b).to_owned());
        } else if a != b {
            return None;
        }
    }
    Some(out)
}

/// 표의 모든 동작을 한 처리기에 잇는다.
pub fn routes() -> Router<Arc<Web>> {
    let mut r = Router::new();
    for a in ACTIONS {
        let filter = match a.method {
            Method::Post => MethodFilter::POST,
            Method::Delete => MethodFilter::DELETE,
        };
        r = r.route(
            a.path,
            on(filter, move |st: State<Arc<Web>>, who: Extension<Caller>, door: Extension<Door>, req: Request| run(st, who, door, a, req)),
        );
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_table_matches_design() {
        let human_only: Vec<&str> = ACTIONS.iter().filter(|a| a.who == Who::Human).map(|a| a.name).collect();
        assert_eq!(
            human_only,
            [
                "star_add",
                "star_move",
                "star_make",
                "star_merge",
                "star_fix",
                "star_rename",
                "star_delete",
                "star_pin",
                "star_unpin",
                "star_split",
                "star_skip",
                "item_trash",
                "item_restore",
                "note_new",
                "note_import",
                "version_restore",
                "file_add",
                "item_file",
                "tag_change",
                "tag_undo",
                "memory_confirm",
                "memory_replace",
                "ledger_auto",
                "ledger_accept",
                "ledger_same",
                "ledger_skip",
                "ledger_instrument",
                "ledger_map",
                "ledger_undo",
                "ledger_lock",
                "ledger_unlock",
                "ledger_post",
                "ledger_discard",
                "ledger_review",
                "ledger_reclass",
                "ledger_confirm",
                "ledger_unverified",
                "ledger_rule_drop",
                "ledger_redo",
                "ledger_void",
                "ledger_receipt",
                "ledger_receipt_drop",
                "ledger_opening",
                "ms_add",
                "ms_move",
                "ms_save",
                "ms_sheets",
                "ms_shelves",
                "ms_sheet_add",
                "ms_snap",
                "ms_snap_name",
                "ms_restore",
                "ledger_add",
                "ledger_account_add",
                "ledger_account_save",
                "ledger_account_keep",
                "ledger_entity_add",
                "ledger_starter",
                "type_new",
                "type_prop",
                "type_option",
                "type_label",
                "type_body",
                "routine_check",
                "routine_add",
                "routine_set",
                "routine_pause",
                "routine_resume",
                "project_new",
                "project_set",
                "project_log",
                "project_stage",
                "project_keep",
                "who_new",
                "who_set",
                "who_stage",
                "delegate",
                "accept",
                "reject",
                "later",
                "bot_trust",
                "module",
                "libretto_send",
                "libretto_skip",
                "libretto_again",
                "libretto_cancel"
            ]
        );
        assert_eq!(find("propose").who, Who::Bot);
        assert_eq!(find("edit").limit, BotLimit::NoNoteBody);
        let (mut paths, mut names) = (std::collections::HashSet::new(), std::collections::HashSet::new());
        for a in ACTIONS {
            assert!(paths.insert((a.method, a.path)), "{} 경로가 겹침", a.name);
            assert!(names.insert(a.name), "{} 이름이 겹침", a.name);
        }
    }

    #[test]
    fn paths_fill_only_plain_values() {
        assert_eq!(find("accept").path_with(&["31"]).as_deref(), Some("/proposals/31/accept"));
        assert_eq!(find("star_move").path_with(&["7"]).as_deref(), Some("/items/7/stars/fix"));
        assert_eq!(find("star_fix").path_with(&["701"]).as_deref(), Some("/about/701/fix"));
        assert_eq!(find("star_rename").path_with(&["701"]).as_deref(), Some("/about/701/rename"));
        assert_eq!(find("star_merge").path_with(&["701"]).as_deref(), Some("/about/701/merge"));
        assert_eq!(find("accept").path_with(&["../x"]), None);
        assert_eq!(find("accept").path_with(&[]), None);
        assert_eq!(find("accept").path_with(&["1", "2"]), None);
        assert_eq!(find("write").path_with(&[]).as_deref(), Some("/items"));
        assert_eq!(find("star_split").path_with(&["701"]).as_deref(), Some("/about/701/split"));
        assert_eq!(find("star_skip").path_with(&["701"]).as_deref(), Some("/about/701/split/skip"));
        assert_eq!(find("libretto_send").path_with(&["301"]).as_deref(), Some("/modules/libretto/send/301"));
        assert_eq!(find("libretto_skip").path_with(&["301"]).as_deref(), Some("/modules/libretto/send/301/skip"));
        assert_eq!(find("libretto_again").path_with(&["7"]).as_deref(), Some("/modules/libretto/sends/7/again"));
        assert_eq!(find("libretto_cancel").path_with(&["7"]).as_deref(), Some("/modules/libretto/sends/7/cancel"));
        assert_eq!(find("task_reopen").path_with(&["201"]).as_deref(), Some("/tasks/201/reopen"));
        assert_eq!(find("item_trash").path_with(&["301"]).as_deref(), Some("/items/301/trash"));
        assert_eq!(find("item_restore").path_with(&["301"]).as_deref(), Some("/items/301/restore"));
        assert_eq!(find("ledger_accept").path_with(&["12-3"]).as_deref(), Some("/ledger/inbox/12-3/accept"));
        assert_eq!(find("ledger_undo").path_with(&["7"]).as_deref(), Some("/ledger/runs/7/undo"));
        assert_eq!(find("ledger_lock").path_with(&["2026-12"]).as_deref(), Some("/ledger/months/2026-12/lock"));
        assert_eq!(find("ledger_accept").path_with(&["12/3"]), None);
        assert_eq!(find("ledger_redo").path_with(&["7001"]).as_deref(), Some("/ledger/txn/7001/redo"));
        assert_eq!(find("ledger_receipt_drop").path_with(&["7001", "900"]).as_deref(), Some("/ledger/txn/7001/receipts/900/drop"));
        assert_eq!(find("ledger_post").path_with(&[]).as_deref(), Some("/ledger/review/post"));
        assert_eq!(find("ledger_account_save").path_with(&[]).as_deref(), Some("/ledger/accounts/save"));
        assert_eq!(find("ledger_starter").path_with(&[]).as_deref(), Some("/ledger/accounts/starter"));
        assert_eq!(find("link_add").path_with(&["201"]).as_deref(), Some("/items/201/links"));
        assert_eq!(find("link_remove").path_with(&["201", "2020"]).as_deref(), Some("/items/201/links/2020/remove"));
        assert_eq!(find("memory_confirm").path_with(&[]).as_deref(), Some("/memory/confirm"));
        assert_eq!(find("memory_replace").path_with(&["301"]).as_deref(), Some("/memory/301/replace"));
        assert_eq!(find("event_skip").path_with(&["401", "2027-01-12"]).as_deref(), Some("/items/401/days/2027-01-12/skip"));
        assert_eq!(find("event_unskip").path_with(&["401", "2027-01-05"]).as_deref(), Some("/items/401/days/2027-01-05/unskip"));
        assert_eq!(find("event_detach").path_with(&["401", "2027-01-12"]).as_deref(), Some("/items/401/days/2027-01-12/detach"));
        assert_eq!(find("event_skip").path_with(&["401", "2027/01/12"]), None);
        assert_eq!(find("task_attach").path_with(&["401"]).as_deref(), Some("/items/401/tasks"));
        assert_eq!(find("ms_add").path_with(&["5208"]).as_deref(), Some("/write/5208/add"));
        assert_eq!(find("ms_move").path_with(&["5208", "5210"]).as_deref(), Some("/write/5208/5210/move"));
        assert_eq!(find("ms_save").path_with(&["5208", "5210"]).as_deref(), Some("/write/5208/5210"));
        assert_eq!(find("ms_sheets").path_with(&["5208", "5210"]).as_deref(), Some("/write/5208/5210/sheets"));
        assert_eq!(find("ms_shelves").path_with(&["5208"]).as_deref(), Some("/write/5208/shelves"));
        assert_eq!(find("ms_sheet_add").path_with(&["5208"]).as_deref(), Some("/write/5208/sheets/add"));
        assert_eq!(find("ms_snap").path_with(&["5208", "5210"]).as_deref(), Some("/write/5208/5210/snapshots"));
        assert_eq!(find("ms_snap_name").path_with(&["5208", "5210", "77"]).as_deref(), Some("/write/5208/5210/snapshots/77/name"));
        assert_eq!(find("ms_restore").path_with(&["5208", "5210", "77"]).as_deref(), Some("/write/5208/5210/snapshots/77/restore"));
        assert_eq!(find("note_new").path_with(&[]).as_deref(), Some("/notes/new"));
        assert_eq!(find("version_restore").path_with(&["301", "4"]).as_deref(), Some("/items/301/versions/4/restore"));
        assert_eq!(find("item_file").path_with(&["301"]).as_deref(), Some("/items/301/files"));
        assert_eq!(find("tag_undo").path_with(&["12"]).as_deref(), Some("/tags/ops/12/undo"));
    }

    #[test]
    fn gate_blocks_bots_from_human_actions_before_anything_else() {
        let bot = Caller::Bot { token: "t".into() };
        let human = Caller::Human { device: "phone.example".into() };
        let device = Caller::Device { ip: std::net::Ipv4Addr::new(100, 64, 0, 2).to_string(), why: "not_listed" };
        let mut h = axum::http::HeaderMap::new();
        assert_eq!(gate(find("accept"), &bot, Door::Local, &h), Err((403, "human_only")));
        assert_eq!(gate(find("module"), &bot, Door::Served, &h), Err((403, "human_only")));
        for name in ["libretto_send", "libretto_skip", "libretto_again", "libretto_cancel"] {
            assert_eq!(gate(find(name), &bot, Door::Served, &h), Err((403, "human_only")), "봇은 밖으로 보내지 못한다: {name}");
        }
        for name in [
            "star_fix",
            "star_move",
            "star_rename",
            "star_merge",
            "star_add",
            "item_trash",
            "item_restore",
            "memory_confirm",
            "memory_replace",
            "note_new",
            "note_import",
            "version_restore",
            "file_add",
            "item_file",
            "tag_change",
            "tag_undo",
        ] {
            assert_eq!(gate(find(name), &bot, Door::Local, &h), Err((403, "human_only")), "{name}");
        }
        // 회계 쓰기와 원고 쓰기는 봇이 못 한다(장부는 주인만, 원고는 봇이 제안만)
        for a in ACTIONS.iter().filter(|a| a.name.starts_with("ledger_") || a.name.starts_with("ms_")) {
            assert_eq!(gate(a, &bot, Door::Served, &h), Err((403, "human_only")), "{}", a.name);
        }
        assert_eq!(gate(find("propose"), &Caller::Local, Door::Local, &h), Err((403, "bot_only")));
        assert_eq!(gate(find("propose"), &human, Door::Served, &h), Err((403, "bot_only")));
        assert_eq!(gate(find("task_done"), &bot, Door::Local, &h), Ok(()));
        assert_eq!(gate(find("accept"), &human, Door::Served, &h), Err((403, "bad_origin")));
        h.insert("host", "mac.example:8769".parse().unwrap());
        h.insert("origin", "https://mac.example:8769".parse().unwrap());
        assert_eq!(gate(find("accept"), &human, Door::Served, &h), Ok(()));
        assert_eq!(gate(find("accept"), &device, Door::Served, &h), Err((403, "device_read_only")));
        // 이 맥 안에서 토큰 없이 온 것은 같은 출처여도 보기만이다(봇과 가를 수 없다)
        let mut local = axum::http::HeaderMap::new();
        local.insert("host", "127.0.0.1:8772".parse().unwrap());
        local.insert("origin", "http://127.0.0.1:8772".parse().unwrap());
        assert_eq!(gate(find("task_done"), &Caller::Local, Door::Local, &local), Err((403, "local_read_only")));
        assert_eq!(gate(find("accept"), &Caller::Local, Door::Local, &local), Err((403, "local_read_only")));
    }

    #[test]
    fn params_follow_the_pattern() {
        assert_eq!(params("/tasks/{id}/done", "/tasks/201/done"), Some(vec!["201".to_owned()]));
        assert_eq!(params("/tasks/{id}/done", "/tasks/201/drop"), None);
        assert_eq!(params("/items", "/items"), Some(vec![]));
    }
}
