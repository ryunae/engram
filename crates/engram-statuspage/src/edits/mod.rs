//! 화면에서 고치기. 앞쪽 경계 함수(`parse`, `device`, `origin_ok`, `owner`, `load`)는 사용자 검토 대상이다. 순서와 조건을 바꾸지 않는다.

use std::process::Command;
use std::time::Duration;

use engram_core::json::{self, LONE, Value};
use engram_core::{CHECKED, ROUTINE, hidden, nfc, proc, py};
use indexmap::IndexMap;

use crate::date::Date;
use crate::repeat;
use crate::v::{R, Stop, at, chars, crash, get, is, items, s_of, same, str_of, truthy, visible};

#[cfg(feature = "agent")]
mod agent;
mod answers;
mod check;
mod item;
#[cfg(feature = "ledger")]
mod ledger;
mod libretto;
mod links;
#[cfg(feature = "manuscript")]
mod ms;
mod once;
mod project;
mod share;
mod types;

#[cfg(feature = "agent")]
pub use agent::*;
use answers::*;
use check::*;
pub use item::*;
#[cfg(feature = "ledger")]
pub use ledger::*;
pub use libretto::*;
use links::*;
#[cfg(feature = "manuscript")]
pub use ms::*;
pub use once::once;
pub use project::*;
pub use share::*;
pub use types::*;

pub const STATUS: [(&str, u16); 18] = [
    ("bad_host", 403),
    ("bad_origin", 403),
    ("no_edit_header", 403),
    ("bad_content_type", 415),
    ("view_only", 403),
    ("edit_off", 503),
    ("bad_request", 400),
    ("not_a_task", 400),
    ("not_a_project", 400),
    ("not_loggable", 400),
    ("not_a_note", 400),
    ("no_stage", 409),
    // 장부 시작 세트를 계정이 이미 있는 장부에 누름, 같은 이름의 개인/사업이 이미 있음
    ("ledger_started", 409),
    ("entity_taken", 409),
    // 공유 링크의 바깥 주소(share_public_url)가 설정에 없어 링크를 만들지 않음
    ("share_no_public", 409),
    // 미연결 언급 잇기: 그 사이 본문이 바뀌어 링크 없이 적은 그 이름이 없거나, 화면에서 고칠 수 없는 긴 본문
    ("no_mention", 409),
    // 화면이 읽은 판이 낡음. 보통은 API 가 답하지만, 고칠 자리를 화면이 고르는 동작(mlink)은 먼저 막는다
    ("version_conflict", 409),
    // 메모 붙이기(napp): 붙이면 노트가 화면에서 고칠 수 있는 길이(NOTE_MAX)를 넘는다
    ("note_full", 409),
];
pub const JOURNAL: &str = "작업일지";
pub const LINK_KIND: &str = "related";
pub const REVIEW_NOTE: &str = "검토: 계속 진행";
/// 「아직 맞음」 단추가 남기는 원문.
pub const FRESH_NOTE: &str = "아직 맞음";
pub const BODY_MAX: usize = 256 * 1024; // 노트 본문(NOTE_MAX 자, \uXXXX 로 적어도)이 들어갈 만큼. 손잡이가 읽는 최대(READ_MAX)와 같다
pub const LOG_MAX: usize = 10000;
/// 화면에서 고칠 수 있는 노트 본문의 글자 수. API 가 8천 자씩 쪽으로 나눠 주는 본문을 이어 붙여 고친다. 할 일·일정 본문과 작업일지는 LOG_MAX 다.
pub const NOTE_MAX: usize = 40000;
pub const LOG_TITLE: usize = 120;
pub const TAG_PICKS: usize = 500;
pub const SUMMARY_MAX: usize = 2000;
pub const WIPE_REASON: &str = "화면에서 지움";
/// 원고 글의 틀 이름(`manuscript.note_frame()`). 원고 화면(/write)의 쓰기는 이 틀의 노트만 받는다.
pub const MS_TYPE: &str = "원고 글";
/// 원고(프로젝트)의 틀 이름.
pub const MS_BOOK: &str = "원고";
/// 공용 자료집의 틀(065). 시트(인물·아이템·장소·설정)를 담고 여러 원고가 `bookmark` 로 잇는다.
pub const MS_SHELF: &str = "자료집";
const ID_TOP: i128 = 10i128.pow(18) - 1;
const VERSION_TOP: i128 = (1 << 31) - 1;
const CHANGES: &[&str] = &["title", "day", "project_id", "body", "tag_list", "wkind", "repeat"];
/// 막힌 일의 종류(작업 칸 kind). 빈 글자는 칸을 지워 그냥 막힘으로 돌린다.
pub const WORK_KINDS: [&str; 3] = ["", "hold", "decision"];
const SUBKINDS: [&str; 6] = ["project", "area", "client", "repo", "person", "place"];
const WIPE_KINDS: &[&str] = &["task", "note", "log", "event", "project"];

/// `STATUS[code]`.
pub fn status(code: &str) -> Option<u16> {
    STATUS.iter().find(|s| s.0 == code).map(|s| s.1)
}

/// `field` 에 `json::LONE` 이 있으면 답을 바이트로 못 쓴다. 손잡이가 답 없이 끊어야 한다.
#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    pub code: &'static str,
    pub field: Option<String>,
    pub log_note: Option<String>,
}

impl Refused {
    pub fn new(code: &'static str) -> Refused {
        Refused { code, field: None, log_note: None }
    }

    pub fn bad(field: &str) -> Refused {
        Refused { code: "bad_request", field: Some(field.to_owned()), log_note: None }
    }

    pub fn view_only(note: impl Into<String>) -> Refused {
        Refused { code: "view_only", field: None, log_note: Some(note.into()) }
    }
}

/// 손잡이가 `except` 로 가르는 둘. `Refused` 와 그 밖의 예외.
pub enum Fail {
    Refused(Refused),
    Stop(Stop),
}

impl From<Refused> for Fail {
    fn from(r: Refused) -> Fail {
        Fail::Refused(r)
    }
}

impl From<Stop> for Fail {
    fn from(s: Stop) -> Fail {
        Fail::Stop(s)
    }
}

pub type E<T> = Result<T, Fail>;
pub type Changes = IndexMap<String, Value>;

/// `id`, `version`, `request_id` 는 없으면 `Null` 이다. `version` 은 손잡이가 항목의 값으로 바꿔 끼운다.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub op: String,
    pub id: Value,
    pub version: Value,
    pub changes: Changes,
    pub request_id: Value,
}

/// `(메서드, 경로, 본문)`.
pub type Api = (&'static str, &'static str, Value);

#[derive(Clone, Copy)]
pub enum Lit {
    S(&'static str),
    True,
}

impl Lit {
    pub fn value(self) -> Value {
        match self {
            Lit::S(s) => Value::str(s),
            Lit::True => Value::Bool(true),
        }
    }
}

pub type Fits = fn(&Changes) -> Result<(), Refused>;
pub type Prep = fn(Edit, &Value, &Value) -> E<Edit>;

pub struct Op {
    pub name: &'static str,
    pub needs: &'static [&'static str],
    pub may: &'static [&'static str],
    pub fixed: &'static [(&'static str, Lit)],
    pub call: fn(&Edit, &str) -> R<Api>,
    pub answer: fn(&Value) -> R<Value>,
    pub renames: &'static [(&'static str, &'static str)],
    pub kept: &'static [&'static str],
    pub fits: Option<Fits>,
    pub kinds: &'static [&'static str],
    /// 손잡이가 항목을 읽은 뒤 Edit 을 채운다.
    pub prep: Option<Prep>,
    /// API·DB 에 열쇠 칸이 없는 만들기. 같은 `request_id` 를 화면 서버가 한 번만 보낸다([`once`]).
    pub once: bool,
}

const BASE: Op = Op {
    name: "",
    needs: &[],
    may: &[],
    fixed: &[],
    call: put_item,
    answer: put_answer,
    renames: &[],
    kept: &["item"],
    fits: None,
    kinds: &["task"],
    prep: None,
    once: false,
};

/// 화면 동작 목록. 개수를 따로 적는 곳은 없다. statuspage_edit E43 이 이 목록을 읽어 동작마다 200 으로 지나간 시험이 있는지 본다.
pub static OPS: &[Op] = &[
    Op { name: "set", needs: &["id", "version"], may: CHANGES, prep: Some(task_fits), ..BASE },
    Op { name: "done", needs: &["id", "version"], fixed: &[("status", Lit::S("done"))], ..BASE },
    Op {
        name: "drop",
        needs: &["id", "version"],
        fixed: &[("status", Lit::S("cancelled"))],
        kinds: &["task", "note", "log", "event"],
        ..BASE
    },
    Op { name: "reopen", needs: &["id", "version"], fixed: &[("status", Lit::S("todo"))], ..BASE },
    Op { name: "back", needs: &["id", "version", "to"], call: body_back, kinds: &["note", "log"], ..BASE },
    // 메모를 다른 노트(`to`) 끝에 붙이고 메모는 휴지통으로. 읽기와 쓰기가 여러 번이라 손잡이가 따로 돈다(note_append)
    Op { name: "napp", needs: &["id", "version", "to"], kinds: &["note"], ..BASE },
    Op { name: "pin", needs: &["id", "version"], fixed: &[("pin", Lit::S("on"))], call: pin, kinds: &["note"], ..BASE },
    Op { name: "unpin", needs: &["id", "version"], fixed: &[("pin", Lit::S("off"))], call: unpin, kinds: &["note"], ..BASE },
    Op {
        name: "add",
        needs: &["request_id", "title"],
        may: &["day", "project_id", "project", "tags", "areas", "with", "repeat", "text"],
        call: capture,
        answer: capture_answer,
        fits: Some(add_fits),
        ..BASE
    },
    Op {
        name: "check",
        needs: &["day", "key", "label", "done", "request_id"],
        call: check,
        renames: &[("invalid_props", "unknown_routine")],
        ..BASE
    },
    Op { name: "fill", needs: &["request_id", "type", "day", "name", "value"], call: fill, ..BASE },
    Op {
        name: "routine",
        needs: &["act", "version"],
        may: &["key", "name", "days", "new_name"],
        call: routine,
        answer: routine_answer,
        kept: &["version", "routines"],
        fits: Some(routine_fits),
        ..BASE
    },
    // 「검토할 프로젝트」 줄의 단추. 버전은 화면이 모르니 손잡이가 항목을 읽어 채운다(for_project)
    Op {
        name: "keep",
        needs: &["id", "request_id"],
        fixed: &[("journal", Lit::S(REVIEW_NOTE))],
        call: keep,
        answer: capture_answer,
        kinds: &["project"],
        ..BASE
    },
    // 시스템 화면 「낡은 지식 노트」 줄의 「아직 맞음」(D-7960). 바뀌는 칸 없이 원문 한 줄만 남겨 마지막 기록 시각을 새로 한다
    Op {
        name: "fresh",
        needs: &["id", "request_id"],
        fixed: &[("said", Lit::S(FRESH_NOTE))],
        call: fresh,
        kinds: &["note"],
        prep: Some(for_fresh),
        ..BASE
    },
    Op { name: "hold", needs: &["id"], fixed: &[("stage", Lit::S("보류"))], kinds: &["project"], prep: Some(for_project), ..BASE },
    Op { name: "finish", needs: &["id"], fixed: &[("stage", Lit::S("완료"))], kinds: &["project"], prep: Some(for_project), ..BASE },
    // 「보류」·「완료·보관」 묶음 줄의 「다시 진행」
    Op { name: "resume", needs: &["id"], fixed: &[("stage", Lit::S("진행중"))], kinds: &["project"], prep: Some(for_project), ..BASE },
    // 원고 고르기(/write)의 「보관」. 되돌리기는 위의 resume 이다
    Op { name: "archive", needs: &["id"], fixed: &[("stage", Lit::S("보관"))], kinds: &["project"], prep: Some(for_project), ..BASE },
    // 할 일·프로젝트 페이지의 「작업일지 남기기」
    Op {
        name: "log",
        needs: &["id", "request_id", "log"],
        call: log_note,
        answer: capture_answer,
        kinds: &["task", "project"],
        prep: Some(for_log),
        ..BASE
    },
    // 노트 페이지의 「노트 남기기」와 일정 더하기 칸
    Op {
        name: "note",
        needs: &["request_id", "log"],
        may: &["tags", "project_id", "day", "areas", "type"],
        call: note,
        answer: capture_answer,
        // 새 노트 화면의 틀 고르기(노트 0-6)가 보낸 틀. 루틴과 원고 글은 제 화면이 만든다
        fits: Some(type_item_fits),
        ..BASE
    },
    Op {
        name: "event",
        needs: &["request_id", "title", "day"],
        may: &["starts_at", "ends_at", "end_day", "repeat", "tz", "areas", "with", "text"],
        call: event,
        answer: capture_answer,
        fits: Some(event_fits),
        ..BASE
    },
    // 반복 일정의 한 회차: 이 날만 제외, 뺀 날 되살리기, 이 날만 따로 떼어 내기(뒤에 skip 이 이어진다)
    Op { name: "skip", needs: &["id", "day"], kinds: &["event"], prep: Some(for_skip), ..BASE },
    Op { name: "unskip", needs: &["id", "day"], kinds: &["event"], prep: Some(for_skip), ..BASE },
    Op {
        name: "detach",
        needs: &["id", "request_id", "day"],
        call: detach,
        answer: capture_answer,
        kinds: &["event"],
        prep: Some(for_detach),
        ..BASE
    },
    // 프로젝트 만들기와 프로젝트 페이지의 「고치기」
    Op {
        name: "pnew",
        needs: &["request_id", "pname"],
        may: &["subkind", "type", "parent"],
        call: project_new,
        answer: project_answer,
        ..BASE
    },
    Op {
        name: "pset",
        needs: &["id", "version"],
        may: &["pname", "status", "due", "summary", "org", "memo", "repos"],
        call: project_set,
        kinds: &["project"],
        prep: Some(for_org),
        ..BASE
    },
    // 노트·일정 페이지의 「고치기」와 「되살리기」(버리기는 drop)
    Op {
        name: "iset",
        needs: &["id", "version"],
        may: &["title", "body", "tag_list", "day", "starts", "ends", "end_day", "repeat", "tz", "project_id"],
        kinds: &["note", "log", "event"],
        prep: Some(item_fits),
        ..BASE
    },
    // 틀 항목 표의 칸 하나. 읽은 props 에 그 칸만 얹어 통째로 보낸다(for_cell). 값 검사는 API 의 틀 검사가 한다
    Op { name: "cell", needs: &["id", "version", "name", "value"], kinds: WIPE_KINDS, prep: Some(for_cell), ..BASE },
    // 틀 항목 표 맨 아래 「+ 새 항목」 줄. 접수(capture) 길로 그 틀의 항목 하나를 만든다. 틀과 종류가 맞는지, 칸 값과 꼭 채울 칸은 API 의 틀 검사가 본다
    Op {
        name: "tnew",
        needs: &["request_id", "type", "kind", "title"],
        may: &["day", "props"],
        call: type_item,
        answer: capture_answer,
        fits: Some(type_item_fits),
        ..BASE
    },
    // 미연결 언급의 "연결": 그 항목 본문에서 링크 없이 적은 첫 이름을 [[이름]] 으로(판 검사)
    Op { name: "mlink", needs: &["id", "version", "mention"], kinds: &["note", "task", "event"], prep: Some(mention_link), ..BASE },
    Op { name: "restore", needs: &["id", "version"], fixed: &[("status", Lit::S("active"))], kinds: &["note", "log", "event"], ..BASE },
    // 카드 판의 화살표와 프로젝트 묶기
    Op { name: "link", needs: &["from", "to"], call: link, answer: link_answer, ..BASE },
    // 일정에서 만든 할 일을 그 일정에 잇는다(달력의 「할 일 더하기」)
    Op { name: "attach", needs: &["from", "to"], call: attach, answer: link_answer, ..BASE },
    Op { name: "dep", needs: &["from", "to"], call: dep_link, answer: link_answer, ..BASE },
    Op { name: "unlock", needs: &["id"], fixed: &[("force", Lit::True)], call: unlock, answer: plain_answer, ..BASE },
    // 봇이 한 일 화면 「오케스트레이터 연결」, 「PM 연결」의 켜고 끄기(POST /rondo/switch, /pm/switch, 주인만). 설정에서 그 연결을 뺐으면 API 가 404 no_route 다
    Op { name: "door", needs: &["on"], call: door, answer: plain_answer, ..BASE },
    Op { name: "pm_door", needs: &["on"], call: pm_door, answer: plain_answer, ..BASE },
    // 봇 묶음 화면의 「묶음 되돌리기」(POST /sets/revert). 주인 이름표라 아무 묶음이나 되돌린다. 7일이 지났거나 이미 되돌렸으면 API 가 409 다.
    // 번호는 항목 번호가 아니라 set_id 로 받는다(id 면 /edit 가 그 번호의 항목을 읽어 종류를 본다)
    Op { name: "set_revert", needs: &["set_id"], call: set_revert, answer: plain_answer, ..BASE },
    // 영역 칸. 한 번 누를 때 연결 하나를 잇는다. 떼기는 unlink 다
    Op { name: "area", needs: &["from", "to"], call: area_link, answer: link_answer, ..BASE },
    Op { name: "unlink", needs: &["link"], call: unlink, answer: plain_answer, ..BASE },
    // 기억 화면의 「이 기억 대체하며 수락」. from 이 새 기억(제안), to 가 옛 기억이다. 수락(iset)은 화면이 이어서 보낸다
    Op { name: "supersede", needs: &["from", "to"], call: supersede, answer: link_answer, ..BASE },
    // 사람, 장소 칸(088). 할 일, 일정, 노트에서 사람이나 장소로 잇는다. 떼기는 unlink 다
    Op { name: "with", needs: &["from", "to"], call: with_link, answer: link_answer, ..BASE },
    // parent 가 null 이면 떼기만 한다(작은 영역 페이지의 「큰 영역 없음」)
    Op { name: "adopt", needs: &["id", "parent"], call: adopt, answer: link_answer, kinds: &["project"], ..BASE },
    Op { name: "spot", needs: &["id", "spots", "drop"], call: save_spot, answer: plain_answer, kinds: &["project"], ..BASE },
    // 메뉴와 일간 카드를 끌어서 정한 순서
    Op { name: "order", needs: &["name", "keys"], call: save_order, answer: plain_answer, ..BASE },
    // 태그 페이지. apply 가 없으면 미리 보기다
    Op { name: "tags", needs: &["tag_op"], may: &["names", "scope", "target", "apply"], call: tag_work, answer: purge_answer, ..BASE },
    Op { name: "tags-undo", needs: &["op_id"], call: tag_undo, answer: purge_answer, ..BASE },
    // 항목 페이지의 「완전 삭제」와 「기록 지우기」. apply 가 없으면 미리 보기다
    Op {
        name: "purge",
        needs: &["id"],
        may: &["contents", "inside", "apply"],
        fixed: &[("reason", Lit::S(WIPE_REASON))],
        call: purge_item,
        answer: purge_answer,
        kinds: WIPE_KINDS,
        ..BASE
    },
    Op {
        name: "clear",
        needs: &["id"],
        may: &["apply"],
        fixed: &[("reason", Lit::S(WIPE_REASON))],
        call: clear_history,
        answer: purge_answer,
        kinds: WIPE_KINDS,
        ..BASE
    },
];

/// 모듈이 내놓는 동작 표와 그 칸 검사(코어 `field` 보다 먼저 본다). 빌드에서 뺀 모듈(cargo feature)은 없다.
type FieldOf = fn(&str, &Value) -> Option<F<Value>>;
static MODULE_OPS: &[(&[Op], FieldOf)] = &[
    #[cfg(feature = "manuscript")]
    (ms::OPS, ms_field),
    #[cfg(feature = "agent")]
    (agent::OPS, agent_field),
];

/// 코어 동작과 빌드된 모듈 동작 전부(시험과 --calls 만 쓴다).
#[cfg(any(test, feature = "testing"))]
pub fn all_ops() -> impl Iterator<Item = &'static Op> {
    OPS.iter().chain(MODULE_OPS.iter().flat_map(|(ops, _)| ops.iter()))
}

/// `OPS.get(name)`. 둘째 값은 그 동작을 낸 모듈의 칸 검사다.
fn op_and_field(name: &str) -> Option<(&'static Op, Option<FieldOf>)> {
    if let Some(op) = OPS.iter().find(|op| op.name == name) {
        return Some((op, None));
    }
    MODULE_OPS.iter().find_map(|(ops, f)| ops.iter().find(|op| op.name == name).map(|op| (op, Some(*f))))
}

pub fn op_of(name: &str) -> Option<&'static Op> {
    op_and_field(name).map(|x| x.0)
}

pub fn parse(raw: &Value) -> Result<Edit, Refused> {
    let Value::Dict(raw) = raw else { return Err(Refused::bad("body")) };
    let Some(Value::Str(name)) = raw.get("op") else { return Err(Refused::bad("op")) };
    let Some((op, module_field)) = op_and_field(name) else { return Err(Refused::bad("op")) };
    let mut wrong: Vec<&str> =
        raw.keys().map(String::as_str).filter(|k| *k != "op" && !op.needs.contains(k) && !op.may.contains(k)).collect();
    // LONE 은 서로게이트 자리에 정렬한다
    wrong.sort_by_key(|k| k.chars().map(|c| if c == LONE { 0xD800 } else { c as u32 }).collect::<Vec<u32>>());
    if wrong.is_empty() {
        wrong = op.needs.iter().copied().filter(|k| !raw.contains_key(*k)).collect();
    }
    if let Some(k) = wrong.first() {
        return Err(Refused::bad(k));
    }
    let mut clean = Changes::new();
    for k in op.needs.iter().chain(op.may) {
        if let Some(v) = raw.get(*k) {
            // adopt 의 parent 만 null 을 받는다(떼기)
            if matches!(v, Value::Null) && op.needs.contains(k) && !(op.name == "adopt" && *k == "parent") {
                return Err(Refused::bad(k));
            }
            // 노트 본문만 길게 받는다. 일정은 item_fits 가 다시 LOG_MAX 로 막는다
            let got = match module_field.and_then(|f| f(k, v)) {
                Some(got) => got,
                None if *k == "body" && op.name == "iset" => body_text(v, NOTE_MAX),
                None if *k == "log" && op.name == "note" => log_upto(v, NOTE_MAX),
                None if *k == "value" && op.name == "cell" => prop_value(v),
                None if *k == "kind" && op.name == "tnew" => one_of(v, &["note", "task", "event"]),
                None if *k == "parent" && op.name == "adopt" => nullable(v, item_id),
                None if *k == "props" && op.name == "tnew" => new_props(v),
                None => field(k, v),
            };
            let Ok(good) = got else { return Err(Refused::bad(k)) };
            clean.insert((*k).to_owned(), good);
        }
    }
    let mut changes: Changes =
        clean.iter().filter(|(k, _)| !matches!(k.as_str(), "id" | "version" | "request_id")).map(|(k, v)| (k.clone(), v.clone())).collect();
    for (k, v) in op.fixed {
        changes.insert((*k).to_owned(), v.value());
    }
    if changes.is_empty() {
        return Err(Refused::bad("changes"));
    }
    if let Some(fits) = op.fits {
        fits(&changes)?;
    }
    // 옮길 글은 id 하나나 ids 여럿 가운데 하나만 받는다
    if op.name == "ms-move" && clean.contains_key("id") == clean.contains_key("ids") {
        return Err(Refused::bad(if clean.contains_key("id") { "ids" } else { "id" }));
    }
    let of = |k: &str| clean.get(k).cloned().unwrap_or(Value::Null);
    Ok(Edit { op: name.clone(), id: of("id"), version: of("version"), changes, request_id: of("request_id") })
}

pub fn to_api(edit: &Edit, owner: &str) -> R<Api> {
    let op = op_of(&edit.op).ok_or_else(|| crash(format!("KeyError: {}", edit.op)))?;
    (op.call)(edit, owner)
}

pub fn answer(edit: &Edit, out: &Value) -> R<Value> {
    let op = op_of(&edit.op).ok_or_else(|| crash(format!("KeyError: {}", edit.op)))?;
    let Value::Dict(got) = (op.answer)(out)? else { return Err(crash("TypeError: 답")) };
    let mut all: Changes = [("ok".to_owned(), Value::Bool(true))].into_iter().collect();
    all.extend(got);
    Ok(Value::Dict(all))
}

/// `[A-Za-z0-9.-]{1,253}`.
fn dns_name(s: &str) -> bool {
    (1..=253).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Hostname 은 보지 않는다. iOS 기기는 모두 localhost 다.
pub fn device(allowed: &[String], tailscale: &str, ip: &str) -> Result<String, Refused> {
    if allowed.is_empty() {
        return Err(Refused::view_only("no_devices"));
    }
    // subprocess 는 널 글자가 든 인자를 ValueError 로 막는다
    if tailscale.contains('\0') || ip.contains('\0') {
        return Err(Refused::view_only("whois_bad_json"));
    }
    let mut cmd = Command::new(tailscale);
    cmd.args(["whois", "--json", ip]);
    // 앱 안 CLI 는 TERM 이 없으면(launchd) GUI 를 띄우려다 실패한다
    cmd.env("TERM", std::env::var_os("TERM").filter(|t| !t.is_empty()).unwrap_or_else(|| "dumb".into()));
    let r = match proc::run(&mut cmd, Duration::from_secs(3)) {
        Ok(r) => r,
        Err(proc::RunError::Timeout) => return Err(Refused::view_only("whois_timeout")),
        Err(proc::RunError::Os(_)) => return Err(Refused::view_only("whois_missing")),
    };
    // text=True 라 어느 쪽이든 글자가 깨지면 ValueError 다
    let (Some(stdout), Some(_)) = (proc::text(&r.stdout), proc::text(&r.stderr)) else {
        return Err(Refused::view_only("whois_bad_json"));
    };
    if !r.status.success() {
        return Err(Refused::view_only("whois_exit"));
    }
    let got = json::loads_marked(&stdout).ok();
    let of_node = |k: &str| match got.as_ref()? {
        Value::Dict(d) => match d.get("Node")? {
            Value::Dict(n) => n.get(k).cloned(),
            _ => None,
        },
        _ => None,
    };
    let (Some(Value::Str(sid)), Some(Value::Str(name))) = (of_node("StableID"), of_node("Name")) else {
        return Err(Refused::view_only("whois_bad_json"));
    };
    if sid.is_empty() || !dns_name(&name) {
        return Err(Refused::view_only("whois_bad_json"));
    }
    if !allowed.contains(&sid) {
        return Err(Refused::view_only(format!("not_listed {name}")));
    }
    Ok(name)
}

/// `host`, `origin` 은 `Host`, `Origin` 머리다. `scheme` 은 그 문의 것(`http://`, `tailscale serve` 뒤는 `https://`)만 받는다.
pub fn origin_ok(host: Option<&str>, origin: Option<&str>, scheme: &str) -> bool {
    let Some(host) = host.filter(|h| !h.is_empty()) else { return false };
    origin.is_none_or(|o| o.strip_prefix(scheme) == Some(host))
}

/// `cfg.raw` 를 받는다.
pub fn owner(raw: &toml::Table) -> Result<String, Refused> {
    let name = raw.get("owner_actor").and_then(toml::Value::as_str).filter(|n| !n.is_empty());
    let actors = raw.get("engram_actors").and_then(toml::Value::as_array);
    match (name, actors) {
        (Some(n), Some(list)) if list.iter().any(|a| a.as_str() == Some(n)) => Ok(n.to_owned()),
        _ => Err(Refused::new("edit_off")),
    }
}

fn push_cp(out: &mut String, cp: u32) -> Option<()> {
    if (0xD800..0xE000).contains(&cp) {
        out.push(LONE);
    } else {
        out.push(char::from_u32(cp)?);
    }
    Some(())
}

/// `decode('utf-8', 'surrogatepass')`.
fn from_utf8(mut b: &[u8]) -> Option<String> {
    let mut out = String::with_capacity(b.len());
    loop {
        match std::str::from_utf8(b) {
            Ok(s) => {
                out.push_str(s);
                return Some(out);
            }
            Err(err) => {
                let (good, bad) = b.split_at(err.valid_up_to());
                out.push_str(std::str::from_utf8(good).ok()?);
                match bad {
                    [0xED, 0xA0..=0xBF, 0x80..=0xBF, ..] => out.push(LONE),
                    _ => return None,
                }
                b = &bad[3..];
            }
        }
    }
}

/// `decode('utf-16-*', 'surrogatepass')`. 짝이 맞으면 합치고, 혼자면 지나간다.
fn from_utf16(b: &[u8], big: bool) -> Option<String> {
    if !b.len().is_multiple_of(2) {
        return None;
    }
    let units = b.as_chunks::<2>().0.iter().map(|c| if big { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) });
    let mut out = String::with_capacity(b.len() / 2);
    for got in char::decode_utf16(units) {
        out.push(got.unwrap_or(LONE));
    }
    Some(out)
}

/// `decode('utf-32-*', 'surrogatepass')`.
fn from_utf32(b: &[u8], big: bool) -> Option<String> {
    if !b.len().is_multiple_of(4) {
        return None;
    }
    let mut out = String::with_capacity(b.len() / 4);
    for c in b.as_chunks::<4>().0 {
        let c = [c[0], c[1], c[2], c[3]];
        push_cp(&mut out, if big { u32::from_be_bytes(c) } else { u32::from_le_bytes(c) })?;
    }
    Some(out)
}

/// `json.loads(bytes)` 의 앞부분. `json.detect_encoding` 을 따라 UTF-8 밖의 본문도 읽는다.
fn decode(b: &[u8]) -> Option<String> {
    match b {
        [0, 0, 0xFE, 0xFF, rest @ ..] => from_utf32(rest, true),
        [0xFF, 0xFE, 0, 0, rest @ ..] => from_utf32(rest, false),
        [0xFE, 0xFF, rest @ ..] => from_utf16(rest, true),
        [0xFF, 0xFE, rest @ ..] => from_utf16(rest, false),
        [0xEF, 0xBB, 0xBF, rest @ ..] => from_utf8(rest),
        [0, 0, _, _, ..] => from_utf32(b, true),
        [0, _, _, _, ..] => from_utf16(b, true),
        [_, 0, 0, 0, ..] => from_utf32(b, false),
        [_, 0, _, _, ..] => from_utf16(b, false),
        [0, _] => from_utf16(b, true),
        [_, 0] => from_utf16(b, false),
        _ => from_utf8(b),
    }
}

/// 못 읽으면 `Null` 이다. `parse` 가 `body` 로 막는다.
/// 짝 없는 서로게이트는 `json::LONE` 이 된다.
pub fn load(body: Option<&[u8]>) -> Value {
    let Some(body) = body.filter(|b| b.len() <= BODY_MAX) else { return Value::Null };
    decode(body).and_then(|t| json::loads_marked(&t).ok()).unwrap_or(Value::Null)
}

pub fn loggable(raw: &Value) -> (String, String) {
    let Value::Dict(d) = raw else { return ("-".to_owned(), "-".to_owned()) };
    let op = match d.get("op") {
        Some(Value::Str(op)) if op_of(op).is_some() => op.clone(),
        _ => "-".to_owned(),
    };
    (op, d.get("id").filter(|n| is_id(n)).map_or("-".to_owned(), str_of))
}

pub fn query_id(s: &str) -> Option<i64> {
    if !(s.bytes().all(|b| b.is_ascii_digit()) && !s.is_empty() && s.len() < 20) {
        return None;
    }
    s.parse().ok().filter(|n| i128::from(*n) >= 1 && i128::from(*n) <= ID_TOP)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RID: &str = "0123456789abcdef0123456789abcdef";

    fn val(s: &str) -> Value {
        json::loads(s).unwrap()
    }

    fn field_of(s: &str) -> Option<String> {
        parse(&val(s)).unwrap_err().field
    }

    #[test]
    fn parse_order() {
        assert_eq!(field_of("[]").as_deref(), Some("body"));
        assert_eq!(field_of(r#"{"op": 1}"#).as_deref(), Some("op"));
        assert_eq!(field_of(r#"{"op": "done", "z": 1, "a": 2, "id": 7}"#).as_deref(), Some("a"));
        assert_eq!(field_of(r#"{"op": "reopen", "id": 7}"#).as_deref(), Some("version"));
        assert_eq!(field_of(r#"{"op": "done", "id": 7.0, "version": 1}"#).as_deref(), Some("id"));
        assert_eq!(field_of(r#"{"op": "done", "id": true, "version": 1}"#).as_deref(), Some("id"));
        assert_eq!(field_of(r#"{"op": "done", "id": 1000000000000000000, "version": 1}"#).as_deref(), Some("id"));
        assert_eq!(field_of(r#"{"op": "set", "id": 7, "version": 3}"#).as_deref(), Some("changes"));
        assert_eq!(field_of(r#"{"op": "routine", "act": "set", "version": 3, "key": "r1"}"#).as_deref(), Some("changes"));
    }

    #[test]
    fn parse_cleans() {
        let e = parse(&val(&format!(r#"{{"op": "add", "request_id": "{RID}", "title": "  é ", "tags": ["가"]}}"#))).unwrap();
        assert_eq!(e.changes.keys().collect::<Vec<_>>(), ["title", "tags"]);
        assert_eq!(e.changes["title"], Value::str("é"));
        let e = parse(&val(r#"{"op": "routine", "act": "add", "version": 3, "name": "요가", "days": [3, 1]}"#)).unwrap();
        assert_eq!(e.changes["days"], val("[1, 3]"));
        assert_eq!(
            parse(&val(r#"{"op": "tags", "tag_op": "add", "names": ["나", "가", "나"]}"#)).unwrap().changes["names"],
            val(r#"["나", "가"]"#)
        );
    }

    #[test]
    fn lone_surrogate_is_hidden() {
        let raw = load(Some(format!(r#"{{"op": "add", "request_id": "{RID}", "title": "\ud800"}}"#).as_bytes()));
        assert_eq!(parse(&raw).unwrap_err().field.as_deref(), Some("title"));
    }

    #[test]
    fn body_encodings() {
        let utf16: Vec<u8> = "{\"a\": 1}".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(load(Some(&utf16)), val(r#"{"a": 1}"#));
        assert_eq!(load(Some(b"\xef\xbb\xbf{}")), val("{}"));
        assert_eq!(load(Some(b"\"\xed\xa0\x80\"")), Value::Str(LONE.to_string()));
        assert_eq!(load(Some(b"\xff")), Value::Null);
        assert_eq!(load(None), Value::Null);
        assert_eq!(load(Some(&vec![b' '; BODY_MAX + 1])), Value::Null);
    }

    #[test]
    fn gates() {
        let h = "http://";
        assert!(origin_ok(Some("a:1"), None, h) && origin_ok(Some("a:1"), Some("http://a:1"), h));
        assert!(!origin_ok(None, None, h) && !origin_ok(Some(""), None, h) && !origin_ok(Some("a:1"), Some("https://a:1"), h));
        assert!(origin_ok(Some("a"), Some("https://a"), "https://") && !origin_ok(Some("a"), Some("http://a"), "https://"));
        assert_eq!(query_id("7"), Some(7));
        for s in ["", "0", "١", "1000000000000000000", "12345678901234567890", "+1", " 1"] {
            assert_eq!(query_id(s), None, "{s}");
        }
        assert_eq!(loggable(&val(r#"{"op": "done", "id": 7, "title": "x"}"#)), ("done".to_owned(), "7".to_owned()));
        assert_eq!(loggable(&Value::Null), ("-".to_owned(), "-".to_owned()));
    }

    #[test]
    fn device_says_why() {
        let list = ["sid".to_owned()];
        let note = |t: &str, list: &[String]| device(list, t, "1").unwrap_err().log_note.unwrap();
        assert_eq!(note("/usr/bin/false", &[]), "no_devices");
        assert_eq!(note("/없는/곳", &list), "whois_missing");
        assert_eq!(note("/usr/bin/false", &list), "whois_exit");
        assert_eq!(note("/usr/bin/true", &list), "whois_bad_json");
        assert_eq!(note("a\0b", &list), "whois_bad_json");
    }

    #[test]
    fn split_text_cuts_long_first_line() {
        assert_eq!(split_text(" 첫 \n 둘 \n"), ("첫".to_owned(), "둘".to_owned()));
        let long = format!("{} 나나나\n둘", "가".repeat(118));
        assert_eq!(split_text(&long), (format!("{}...", "가".repeat(117)), long.clone()));
    }

    /// 회차 칸(062). 번호와 목표 글자는 숫자 7자리까지, 발행일은 날짜다. 화면은 글자로 보내고 props 에는 숫자로 든다.
    #[test]
    fn goal_fields() {
        let goal = |v: &str| format!(r#"{{"op": "ms-goal", "id": 7, "version": 3, "daily_target": {v}}}"#);
        for bad in [r#""3천""#, "3000", r#""12345678""#, r#""-5""#] {
            assert_eq!(field_of(&goal(bad)).as_deref(), Some("daily_target"), "{bad}");
        }
        assert_eq!(field_of(r#"{"op": "ms-goal", "id": 7, "version": 3}"#).as_deref(), Some("daily_target"));
        let book = val(r#"{"type": "원고", "props": {"episode_target": 4000, "daily_target": 1000}}"#);
        let after = |v: &str| {
            let Ok(e) = for_goal(parse(&val(&goal(v))).unwrap(), &book, &Value::Null) else { panic!("for_goal") };
            assert_eq!(e.changes.len(), 1);
            e.changes["props"].clone()
        };
        assert_eq!(after(r#""03000""#), val(r#"{"episode_target": 4000, "daily_target": 3000}"#), "숫자는 숫자로, 다른 칸은 그대로");
        assert_eq!(after(r#""""#), val(r#"{"episode_target": 4000}"#), "빈 값은 칸을 지운다");
        assert_eq!(after(r#""0""#), val(r#"{"episode_target": 4000}"#), "0 도 지운다");
        let plain = val(r#"{"type": null, "props": {}}"#);
        assert!(for_goal(parse(&val(&goal(r#""10""#))).unwrap(), &plain, &Value::Null).is_err(), "원고가 아니면 거절");
    }

    #[test]
    fn episode_fields() {
        let set = |more: &str| format!(r#"{{"op": "ms-set", "id": 7, "version": 3, {more}}}"#);
        for (bad, field) in [
            (r#""episode_no": "12화""#, "episode_no"),
            (r#""episode_no": 12"#, "episode_no"),
            (r#""target_chars": "12345678""#, "target_chars"),
            (r#""target_chars": "-5""#, "target_chars"),
            (r#""published_at": "2026-02-30""#, "published_at"),
            (r#""published_at": "내일""#, "published_at"),
        ] {
            assert_eq!(field_of(&set(bad)).as_deref(), Some(field), "{bad}");
        }
        let e = parse(&val(&set(r#""episode_no": "012", "target_chars": "", "published_at": "2026-11-25""#))).unwrap();
        let item = val(r#"{"type": "원고 글", "props": {"role": "episode", "target_chars": 4000, "label": "파랑"}}"#);
        let Ok(e) = for_ms(e, &item, &Value::Null) else { panic!("for_ms") };
        assert_eq!(
            e.changes.get("props"),
            Some(&val(r#"{"role": "episode", "label": "파랑", "episode_no": 12, "published_at": "2026-11-25"}"#)),
            "빈 값은 지우고 숫자는 숫자로, 다른 칸은 그대로"
        );
        assert_eq!(e.changes.len(), 1);

        let add =
            |more: &str| format!(r#"{{"op": "ms-add", "request_id": "{RID}", "parent": 5, "title": "새 화", "role": "episode"{more}}}"#);
        assert_eq!(field_of(&add(r#", "episode_no": "x""#)).as_deref(), Some("episode_no"));
        assert_eq!(field_of(&add("").replace("episode", "volume")).as_deref(), Some("role"));
        let body = |more: &str| ms_add(&parse(&val(&add(more))).unwrap(), "user").unwrap().2;
        let numbered = body(r#", "episode_no": "13""#);
        assert_eq!(get(&numbered, "props").unwrap(), &val(r#"{"episode_no": 13}"#));
        assert!(is(get(&numbered, "role").unwrap(), "episode") && matches!(get(&numbered, "episode_no").unwrap(), Value::Null));
        assert!(matches!(get(&body(r#", "episode_no": """#), "props").unwrap(), Value::Null), "번호가 비면 props 를 보내지 않는다");
        assert!(matches!(get(&body(""), "props").unwrap(), Value::Null));
    }

    /// 옮길 글은 `id` 하나나 `ids` 여럿(200개까지) 가운데 하나만 받는다. `ids` 는 그대로 API 로 가고 `id` 는 붙지 않는다.
    #[test]
    fn move_takes_one_or_many() {
        let mv = |more: &str| format!(r#"{{"op": "ms-move", "parent": 5{more}}}"#);
        for (bad, field) in [
            ("", "id"),
            (r#", "id": 7, "ids": [8]"#, "ids"),
            (r#", "ids": []"#, "ids"),
            (r#", "ids": [7, "8"]"#, "ids"),
            (r#", "ids": 7"#, "ids"),
        ] {
            assert_eq!(field_of(&mv(bad)).as_deref(), Some(field), "{bad}");
        }
        let many = format!(r#", "ids": [{}]"#, vec!["9"; 201].join(","));
        assert_eq!(field_of(&mv(&many)).as_deref(), Some("ids"), "201개는 받지 않는다");
        let body = |more: &str| ms_move(&parse(&val(&mv(more))).unwrap(), "user").unwrap().2;
        assert_eq!(body(r#", "ids": [7, 8], "before": 3"#), val(r#"{"actor": "user", "parent": 5, "ids": [7, 8], "before": 3}"#));
        assert_eq!(body(r#", "id": 7"#), val(r#"{"actor": "user", "id": 7, "parent": 5}"#));
    }

    /// 자료 칸의 잇기는 cast·setting·bookmark 만 받고, 고른 종류 그대로 `/link` 로 간다. 판의 선(`link`, related)과 섞이지 않는다.
    #[test]
    fn ms_link_takes_only_sheet_kinds() {
        let tie = |kind: &str| format!(r#"{{"op": "ms-link", "from": 201, "to": 302, "kind": "{kind}"}}"#);
        for kind in MS_LINKS {
            let (method, path, body) = ms_link(&parse(&val(&tie(kind))).unwrap(), "user").unwrap();
            assert_eq!((method, path), ("POST", "/link"));
            assert_eq!(body, val(&format!(r#"{{"actor": "user", "from": 201, "to": 302, "kind": "{kind}"}}"#)));
        }
        for bad in ["related", "in", "depends_on", ""] {
            assert_eq!(field_of(&tie(bad)).as_deref(), Some("kind"), "{bad}");
        }
        assert_eq!(field_of(r#"{"op": "ms-link", "from": 201, "to": 302}"#).as_deref(), Some("kind"));
        for role in ["item", "lore"] {
            let add = format!(r#"{{"op": "ms-add", "request_id": "{RID}", "parent": 5, "title": "나침반", "role": "{role}"}}"#);
            assert!(parse(&val(&add)).is_ok(), "{role}");
        }
    }

    #[test]
    fn ai_takes_one_seat() {
        let raw = |s: &str| engram_core::json::loads(s).unwrap();
        let e = parse(&raw(
            r#"{"op": "ai", "module": "manuscript", "engine": "claude", "model": "claude-opus-5-5", "effort": "high", "fallback": true, "month_cap_usd": 0, "labels": ["claude-code", "claude-code"]}"#,
        ))
        .unwrap_or_else(|r| panic!("{r:?}"));
        let (method, path, body) = to_api(&e, "user").unwrap_or_else(|_| panic!("to_api"));
        assert_eq!((method, path), ("POST", "/agent/assign"));
        assert_eq!(
            json::dumps(&body, false, false),
            r#"{"actor": "user", "module": "manuscript", "engine": "claude", "model": "claude-opus-5-5", "effort": "high", "fallback": true, "month_cap_usd": 0, "labels": ["claude-code"]}"#
        );
        assert!(parse(&raw(r#"{"op": "ai", "module": "report", "engine": "off"}"#)).is_ok());
        for (bad, field) in [
            (r#"{"op": "ai", "module": "billing", "engine": "off"}"#, "module"),
            (r#"{"op": "ai", "module": "work", "engine": "gpt"}"#, "engine"),
            (r#"{"op": "ai", "module": "work", "engine": "claude", "model": "a b"}"#, "model"),
            (r#"{"op": "ai", "module": "work", "engine": "claude", "effort": "extreme"}"#, "effort"),
            (r#"{"op": "ai", "module": "work", "engine": "claude", "month_cap_usd": 1001}"#, "month_cap_usd"),
            (r#"{"op": "ai", "module": "work", "engine": "claude", "month_cap_usd": -1}"#, "month_cap_usd"),
            (r#"{"op": "ai", "module": "work", "engine": "claude", "fallback": "yes"}"#, "fallback"),
            (r#"{"op": "ai", "module": "work", "engine": "grok", "labels": ["a b"]}"#, "labels"),
            (r#"{"op": "ai", "engine": "off"}"#, "module"),
        ] {
            assert_eq!(parse(&raw(bad)), Err(Refused::bad(field)), "{bad}");
        }
    }

    #[test]
    fn ops_table() {
        let names: std::collections::BTreeSet<&str> = all_ops().map(|op| op.name).collect();
        assert_eq!(names.len(), all_ops().count(), "동작 이름이 겹치지 않는다");
        assert!(all_ops().all(|op| op.needs.iter().chain(op.may).all(|k| k.is_ascii())));
    }
}
