//! 론도 작업실의 작업 목록 읽기(`board.read.v1`). 론도는 엔그램에 아무것도 보내지 않고, 엔그램이 론도 연결을 켰을 때만 작업실을
//! 읽는다. 답을 읽어 화면과 저장에 쓸 모양으로 고르는 것까지가 이 크레이트의 일이고, 묻기(HTTP)와 저장은 쓰는 쪽이 한다.
//!
//! # 묻기
//! 작업실의 `GET /api/board`(이 맥 안 주소). 토큰도 봉투도 물음 칸도 없다. 맥이 작업실의 폴더 읽기를 막았으면 목록 대신 503 이 온다.
//! 목록을 다 읽지 못하면 일부만 주지 않는다. 그래서 읽는 쪽은 실패하면 마지막으로 받은 목록을 그대로 둔다.
//!
//! # 답(200)
//! ```json
//! {"type": "board.read.v1", "at": "2026-12-28T17:30:09+09:00", "jobs": [
//!   {"group": "me", "title": "...", "repo": "garden", "at": "2026-12-28T17:29:40+09:00", "job": "garden/key-ai",
//!    "state": "승인 기다림", "step": 4, "url": "https://room.example/#job-1f0c"},
//!   {"group": "done", "title": "...", "repo": "garden", "at": "2026-12-28T16:49:00+09:00", "job": "garden/fast",
//!    "url": "https://room.example/#job-77aa", "pr": "https://github.com/example/garden/pull/32"}]}
//! ```
//! - `type`: `board.read.v1`. 맨 위 `at`: 작업실이 답한 때(RFC 3339, 시간대 포함). 읽는 쪽은 쓰지 않고 모양만 본다.
//! - `jobs`: [`JOBS_MOST`] 개까지. 론도는 나를 기다림, 하는 중, 끝남 차례로, 묶음 안에서는 새것부터 주지만 차례는 검사하지 않는다.
//! - 꼭 있는 칸: `group`([`JobGroup`]), `title`(한 줄 [`TITLE`] 자까지, 빌 수 있다), `repo`(한 줄 [`REPO`] 자까지), `at`(마지막으로
//!   움직인 때).
//! - 없어도 되는 칸: `job`(`저장소/일`, 영문, 숫자, `.` `_` `-` 와 `/` 하나, [`JOB`] 바이트까지, 답 안에서 하나뿐), `state`(한 줄
//!   [`STATE`] 자까지, 모르는 글자도 받는다), `step`(1부터 7), `url`(작업실의 그 일, [`URL`] 자까지), `pr`(끝남에서,
//!   `https://github.com/주인/저장소/pull/숫자`).
//! - `url` 이 등록한 작업실 https 주소 안이 아니면, `pr` 의 모양이 다르면 그 칸만 버린다(일은 남는다). 그 밖의 칸 꼴이 틀리거나
//!   길이를 넘으면 목록 전체를 받지 않는다. 여기 적지 않은 칸은 읽지 않는다. 받은 글자는 자료이고 화면은 글자로만 그린다.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::receive::is_time;
use crate::send::inside;
use crate::{Code, Refusal};

/// 답의 `type`.
pub const BOARD_TYPE: &str = "board.read.v1";
/// 답 하나의 상한(바이트).
pub const BOARD_MAX: usize = 256 * 1024;
/// 일 수의 상한.
pub const JOBS_MOST: usize = 300;
pub const TITLE: usize = 80;
pub const REPO: usize = 100;
pub const STATE: usize = 40;
pub const JOB: usize = 120;
pub const URL: usize = 300;
const STEP_MOST: u64 = 7;

/// 일이 있는 묶음.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JobGroup {
    /// 나를 기다림(사람이 작업실에서 승인하거나 답할 차례).
    Me,
    /// 하는 중.
    On,
    /// 끝남.
    Done,
}

impl JobGroup {
    pub const ALL: [JobGroup; 3] = [JobGroup::Me, JobGroup::On, JobGroup::Done];

    pub fn name(self) -> &'static str {
        match self {
            JobGroup::Me => "me",
            JobGroup::On => "on",
            JobGroup::Done => "done",
        }
    }

    pub fn of(name: &str) -> Option<JobGroup> {
        JobGroup::ALL.into_iter().find(|g| g.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardJob {
    pub group: JobGroup,
    /// 빈 글자일 수 있다.
    pub title: String,
    pub repo: String,
    /// 마지막으로 움직인 때(RFC 3339, 받은 그대로).
    pub at: String,
    pub job: Option<String>,
    pub state: Option<String>,
    pub step: Option<u64>,
    /// 작업실의 그 일(등록한 작업실 주소 안의 것만).
    pub url: Option<String>,
    /// 끝난 일의 PR(모양이 맞는 것만).
    pub pr: Option<String>,
}

/// 작업 목록 읽기의 답.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardRead {
    pub at: String,
    pub jobs: Vec<BoardJob>,
}

fn bad(field: impl Into<String>, why: impl Into<String>) -> Refusal {
    Refusal { code: Code::BadData, field: field.into(), detail: why.into() }
}

/// 한 줄 글자. 줄바꿈과 제어 글자가 없다.
fn one_line(s: &str) -> bool {
    !s.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

/// `저장소/일`: 영문, 숫자, `.` `_` `-` 로 된 두 토막을 `/` 하나로 이은 것.
pub fn is_job(s: &str) -> bool {
    let part = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    s.len() <= JOB && s.split_once('/').is_some_and(|(repo, name)| part(repo) && part(name))
}

/// `https://github.com/주인/저장소/pull/숫자` 하나.
pub fn is_pr(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("https://github.com/") else { return false };
    let part = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    let bits: Vec<&str> = rest.split('/').collect();
    s.len() <= URL
        && bits.len() == 4
        && part(bits[0])
        && part(bits[1])
        && bits[2] == "pull"
        && !bits[3].is_empty()
        && bits[3].len() <= 9
        && bits[3].bytes().all(|b| b.is_ascii_digit())
        && !bits[3].starts_with('0')
}

fn take(m: &mut Map<String, Value>, key: &str) -> Option<Value> {
    m.remove(key).filter(|v| !v.is_null())
}

/// 일 한 줄의 칸들.
struct Row {
    at: String,
    map: Map<String, Value>,
}

impl Row {
    fn bad(&self, key: &str, why: impl Into<String>) -> Refusal {
        bad(format!("{}.{key}", self.at), why)
    }

    fn text(&mut self, key: &str) -> Result<Option<String>, Refusal> {
        match take(&mut self.map, key) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(self.bad(key, "글자가 아님")),
        }
    }

    /// 한 줄 `most` 자까지.
    fn line(&mut self, key: &str, most: usize) -> Result<Option<String>, Refusal> {
        let Some(s) = self.text(key)? else { return Ok(None) };
        let now = s.chars().count();
        if now > most {
            return Err(self.bad(key, format!("{most}자까지. 지금 {now}자")));
        }
        if !one_line(&s) {
            return Err(self.bad(key, "한 줄이 아님"));
        }
        Ok(Some(s))
    }

    fn need(&mut self, key: &str, most: usize) -> Result<String, Refusal> {
        self.line(key, most)?.ok_or_else(|| self.bad(key, "없음"))
    }

    fn read(mut self, room: &str) -> Result<BoardJob, Refusal> {
        let group = self.text("group")?.ok_or_else(|| self.bad("group", "없음"))?;
        let group = JobGroup::of(&group).ok_or_else(|| self.bad("group", "me, on, done 가 아님"))?;
        let title = self.need("title", TITLE)?;
        let repo = self.need("repo", REPO)?;
        let at = self.text("at")?.ok_or_else(|| self.bad("at", "없음"))?;
        if !is_time(&at) {
            return Err(self.bad("at", "2026-12-28T17:29:40+09:00 같은 모양이 아님"));
        }
        let job = self.text("job")?;
        if job.as_deref().is_some_and(|j| !is_job(j)) {
            return Err(self.bad("job", format!("저장소/일 모양(영문, 숫자, . _ - 와 / 하나)으로 {JOB}자까지가 아님")));
        }
        let state = self.line("state", STATE)?.filter(|s| !s.trim().is_empty());
        let step = match take(&mut self.map, "step") {
            None => None,
            Some(v) => {
                Some(v.as_u64().filter(|n| (1..=STEP_MOST).contains(n)).ok_or_else(|| self.bad("step", "1부터 7까지의 정수가 아님"))?)
            }
        };
        let url = self.text("url")?;
        if let Some(u) = &url {
            let now = u.chars().count();
            if now > URL {
                return Err(self.bad("url", format!("{URL}자까지. 지금 {now}자")));
            }
        }
        let url = url.filter(|u| inside(room, u));
        let pr = self.text("pr")?.filter(|p| is_pr(p));
        Ok(BoardJob { group, title, repo, at, job, state, step, url, pr })
    }
}

impl BoardRead {
    /// 답(200 의 몸)을 읽는다. `room` 은 등록해 둔 작업실의 https 주소(`https://room.example:8611`, 끝에 `/` 없이)이고, `url` 은
    /// 그 안의 것만 남긴다. 비었으면 `url` 을 하나도 남기지 않는다. 거절하면 목록 전체를 받지 않은 것이다(마지막 목록을 그대로 둔다).
    /// `field` 는 `jobs.3.title` 처럼 어긋난 칸이다.
    pub fn read(raw: &[u8], room: &str) -> Result<BoardRead, Refusal> {
        if raw.len() > BOARD_MAX {
            return Err(Refusal { code: Code::TooLarge, field: String::new(), detail: format!("{}KB 까지", BOARD_MAX / 1024) });
        }
        let root: Value = serde_json::from_slice(raw).map_err(|_| Refusal {
            code: Code::BadJson,
            field: String::new(),
            detail: "JSON 이 아님".into(),
        })?;
        let Value::Object(mut map) = root else { return Err(bad("", "JSON 객체가 아님")) };
        match take(&mut map, "type") {
            Some(Value::String(t)) if t == BOARD_TYPE => {}
            Some(_) => return Err(bad("type", format!("{BOARD_TYPE} 가 아님"))),
            None => return Err(bad("type", "없음")),
        }
        let at = match take(&mut map, "at") {
            Some(Value::String(t)) if is_time(&t) => t,
            Some(_) => return Err(bad("at", "2026-12-28T17:30:09+09:00 같은 모양이 아님")),
            None => return Err(bad("at", "없음")),
        };
        let list = match take(&mut map, "jobs") {
            Some(Value::Array(list)) => list,
            Some(_) => return Err(bad("jobs", "목록이 아님")),
            None => return Err(bad("jobs", "없음")),
        };
        if list.len() > JOBS_MOST {
            return Err(bad("jobs", format!("{JOBS_MOST}개까지. 지금 {}개", list.len())));
        }
        let mut jobs = Vec::with_capacity(list.len());
        let mut names = HashSet::new();
        for (i, v) in list.into_iter().enumerate() {
            let at = format!("jobs.{i}");
            let Value::Object(map) = v else { return Err(bad(at, "JSON 객체가 아님")) };
            let job = Row { at: at.clone(), map }.read(room)?;
            if let Some(n) = &job.job
                && !names.insert(n.clone())
            {
                return Err(bad(format!("{at}.job"), "같은 job 이 두 줄"));
            }
            jobs.push(job);
        }
        Ok(BoardRead { at, jobs })
    }

    /// 읽은 그대로 다시 적은 것(모든 칸, 없는 값은 null). 쓰는 쪽은 이것을 저장하고, 정본 예시의 기대값도 이 모양이다.
    pub fn data(&self) -> Value {
        let jobs: Vec<Value> = self
            .jobs
            .iter()
            .map(|j| {
                json!({
                    "group": j.group.name(), "title": j.title, "repo": j.repo, "at": j.at, "job": j.job, "state": j.state,
                    "step": j.step, "url": j.url, "pr": j.pr,
                })
            })
            .collect();
        json!({"type": BOARD_TYPE, "at": self.at, "jobs": jobs})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_names() {
        for ok in ["garden/key-ai", "a/b", "my.repo/fix_1-2", &format!("{}/{}", "r".repeat(60), "j".repeat(59))] {
            assert!(is_job(ok), "{ok}");
        }
        for no in ["", "garden", "/x", "x/", "a/b/c", "a b/c", "가/나", &format!("{}/{}", "r".repeat(60), "j".repeat(60))] {
            assert!(!is_job(no), "{no}");
        }
    }

    #[test]
    fn pull_links() {
        assert!(is_pr("https://github.com/example/garden/pull/32"));
        assert!(is_pr("https://github.com/ex.ample/gar_den-2/pull/1"));
        for no in [
            "http://github.com/example/garden/pull/32",
            "https://github.com/example/garden/pull/032",
            "https://github.com/example/garden/pull/",
            "https://github.com/example/garden/issues/32",
            "https://github.com/example/garden/pull/32/files",
            "https://github.com/example/garden/pull/32?x=1",
            "https://gitlab.com/example/garden/pull/32",
            "https://github.com/example/pull/32",
            "https://github.com/example/garden/pull/1234567890",
        ] {
            assert!(!is_pr(no), "{no}");
        }
    }
}
