//! PM(여러 프로젝트를 한곳에서 점검하는 도구)이 엔그램을 부르는 길의 모양. PM 이 읽고 PM 이 남긴다. 엔그램이 PM 에 묻는
//! 것은 첫 화면에 보일 확정할 점검 수 하나뿐이다([`PmWaiting`]).
//! 프로젝트와 할 일의 원본은 엔그램, 점검과 위험과 결정의 원본은 PM 이다. 봉투는 쓰지 않는다(같은 맥 안의 HTTP 호출이고, 되풀이는
//! `source_key` 가 막는다). 그래서 [`Kind`](crate::Kind) 에 넣지 않는다.
//!
//! # 길
//! 모두 머리 `Authorization: Bearer` 에 pm 범위 토큰. 연결이 닫혀 있으면 모두 404 `connection_off`, 엔그램에 PM 모듈이 없으면 404 `no_route`.
//! - `GET /pm/projects`: 틀이 프로젝트인 것 모두(끝난 것도, `stage` 로 가른다). 예시 `contract/pm/projects.json`
//! - `GET /pm/project?id=&days=`: 그 하나의 점검 재료. `days` 는 기본 7, 1~31(벗어나면 가까운 끝). 칸마다 50줄까지. 없으면 404 `not_found`. 예시 `contract/pm/project.json`
//! - `GET /pm/timeline?from=&to=`: 두 날 사이(두 날 다, 366일까지)에 놓인 할 일을 프로젝트마다. 목록과 같은 프로젝트가 같은 차례로 모두 나온다. 하나에 200줄까지. 예시 `contract/pm/timeline.json`
//! - `POST /pm/record`: 사람이 확정한 점검이나 정한 결정 하나를 그 프로젝트의 작업일지에 한 줄 남긴다([`PmRecord`]). 예시 `contract/pm/record/`
//!
//! 거꾸로 엔그램이 읽는 길 하나(설정 `[pm] waiting`, 같은 맥 안, 토큰 없음): PM 의 `GET /waiting.json`. 연결이 열려 있고 주인이 첫 화면을 열 때만
//! 부른다. 예시 `contract/pm/waiting.json`
//!
//! # 읽기의 칸
//! - 번호는 정수, 날짜는 `2027-01-08`, 때는 RFC 3339. `stage` 는 `계획중`, `진행중`, `완료`, `중단` 이거나 null, `due`, `last_at`, `next_due`, `day` 는 null 일 수 있다.
//! - `last_at`: 사람이 마지막으로 손댄 때(봇 기록은 빠진다). `overdue`: 날짜가 지난 남은 할 일 수. `done_week`: 오늘까지 이레 동안 끝난 수.
//! - `done` 의 `by`: 끝낸 이름표. 사람과 봇을 가른다. 본문과 태그는 어디에도 없다. 엔그램에서 가린 것은 처음부터 없는 것처럼 빠진다.
//! - 기간 읽기의 `status` 는 `todo`, `blocked`, `done`. `day` 는 남은 일이면 그 일의 날짜, `done` 이면 끝난 날이고 늘 있다. `undated`: 날짜 없는 남은 일 수. `more`: 잘린 줄 수(남은 일을 먼저 준다).
//! - 읽는 쪽은 모르는 칸을 지나친다.

use serde_json::{Value, json};

use crate::cells::Cells;
use crate::receive::is_time;
use crate::{Code, Refusal};

/// 본문 하나의 상한(바이트).
pub const RECORD_MAX: usize = 32 * 1024;
pub const RECORD_KEY: usize = 120;
pub const RECORD_TITLE: usize = 200;
pub const RECORD_BODY: usize = 4000;

/// PM 의 `GET /waiting.json` 답의 상한(바이트).
pub const WAITING_MAX: usize = 4 * 1024;

/// 사람이 확정하기를 기다리는 점검 수. 모르는 칸은 지나친다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PmWaiting(pub u32);

impl PmWaiting {
    pub fn read(raw: &[u8]) -> Result<PmWaiting, Refusal> {
        let no = |code, field: &str, detail: &str| Refusal { code, field: field.to_owned(), detail: detail.to_owned() };
        if raw.len() > WAITING_MAX {
            return Err(no(Code::TooLarge, "", "4KB 까지"));
        }
        let Ok(root) = serde_json::from_slice::<Value>(raw) else { return Err(no(Code::BadJson, "", "JSON 이 아님")) };
        let n = root.get("waiting").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
        n.map(PmWaiting).ok_or_else(|| no(Code::BadData, "waiting", "0 이상의 정수가 아님"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordKind {
    /// 확정한 점검.
    Check,
    /// 정한 결정.
    Decision,
}

impl RecordKind {
    pub const ALL: [RecordKind; 2] = [RecordKind::Check, RecordKind::Decision];

    pub fn name(self) -> &'static str {
        match self {
            RecordKind::Check => "check",
            RecordKind::Decision => "decision",
        }
    }

    pub fn of(name: &str) -> Option<RecordKind> {
        RecordKind::ALL.into_iter().find(|k| k.name() == name)
    }
}

/// `POST /pm/record` 의 본문. `body` 말고는 꼭 있어야 한다. 모르는 칸은 지나친다.
/// 답은 `{"id": 작업일지 번호, "replayed": false}` 이고 처음이면 201, 같은 열쇠와 같은 내용이 또 왔으면 200 과 `replayed: true` 다.
/// 같은 열쇠로 다른 내용이면 409 `source_key_reused` 이니, 고친 점검은 판 번호를 넣은 새 열쇠로 보낸다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PmRecord {
    /// 되풀이를 막는 열쇠. 한 줄, 120자까지. 예: `check:12:v1`
    pub source_key: String,
    pub project: u64,
    pub kind: RecordKind,
    /// 확정하거나 정한 때. 다시 보낼 때도 같은 값이어야 같은 내용이다.
    pub at: String,
    /// 한 줄 요약, 200자까지.
    pub title: String,
    /// 덧붙일 글, 4000자까지. 없으면 빈 글.
    pub body: String,
}

impl PmRecord {
    pub fn read(raw: &[u8]) -> Result<PmRecord, Refusal> {
        let whole = |code, detail: String| Refusal { code, field: String::new(), detail };
        if raw.len() > RECORD_MAX {
            return Err(whole(Code::TooLarge, format!("{}KB 까지", RECORD_MAX / 1024)));
        }
        let Ok(root) = serde_json::from_slice::<Value>(raw) else { return Err(whole(Code::BadJson, "JSON 이 아님".into())) };
        let Value::Object(map) = root else { return Err(whole(Code::BadData, "JSON 객체가 아님".into())) };
        let has_body = map.get("body").is_some_and(|b| b != "");
        let mut c = Cells::plain(map);
        let source_key = c.line("source_key", RECORD_KEY)?;
        let project = match c.take("project") {
            None => return Err(c.bad("project", "없음")),
            // Postgres bigint 안의 번호만
            Some(v) => {
                v.as_u64().filter(|n| *n > 0 && i64::try_from(*n).is_ok()).ok_or_else(|| c.bad("project", "1 이상의 정수가 아님"))?
            }
        };
        let kind = c.line("kind", 20)?;
        let kind = RecordKind::of(&kind).ok_or_else(|| c.bad("kind", "check, decision 이 아님"))?;
        let at = c.line("at", 40)?;
        if !is_time(&at) {
            return Err(c.bad("at", "2027-01-08T17:30:00+09:00 같은 모양이 아님"));
        }
        let title = c.line("title", RECORD_TITLE)?;
        let body = if has_body { c.body("body", RECORD_BODY)? } else { String::new() };
        Ok(PmRecord { source_key, project, kind, at, title, body })
    }

    /// 보낼 글.
    pub fn data(&self) -> Value {
        json!({"source_key": self.source_key, "project": self.project, "kind": self.kind.name(), "at": self.at, "title": self.title,
               "body": self.body})
    }
}
