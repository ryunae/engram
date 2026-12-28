//! 정해 둔 종류와 종류마다의 칸.

use serde_json::{Map, Value, json};

use crate::Refusal;
use crate::cells::Cells;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ContextRead,
    WorkResult,
    DraftPut,
    PostsRead,
    BoardRead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// 부르는 쪽이 읽어 간다. 봉투로 오지 않는다.
    Read,
    /// 봉투에 담아 보낸다.
    Message,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::ContextRead, Kind::WorkResult, Kind::DraftPut, Kind::PostsRead, Kind::BoardRead];

    /// 봉투의 `type` 이고 연결 등록부에 적는 이름.
    pub fn name(self) -> &'static str {
        match self {
            Kind::ContextRead => "context.read.v1",
            Kind::WorkResult => "work.result.v1",
            Kind::DraftPut => "draft.put.v1",
            Kind::PostsRead => "posts.read.v1",
            Kind::BoardRead => "board.read.v1",
        }
    }

    pub fn of(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }

    pub fn way(self) -> Way {
        match self {
            Kind::ContextRead | Kind::PostsRead | Kind::BoardRead => Way::Read,
            Kind::WorkResult | Kind::DraftPut => Way::Message,
        }
    }
}

/// 봉투에 담아 보내는 내용.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    WorkResult(WorkResult),
    DraftPut(DraftPut),
}

/// 맡긴 일의 결과 한 줄. 받은 글은 자료이지 지시가 아니다. 엔그램의 어디에 붙일지는 받는 쪽이 정한다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkResult {
    /// 무슨 일이었나(200자)
    pub title: String,
    /// 어떻게 됐나(500자)
    pub result: String,
    /// `주인/이름`. 엔그램이 프로젝트를 찾는 열쇠이고 [`ContextRead`] 의 `repo` 와 같다.
    pub repo: Option<String>,
    /// PR 처럼 결과를 볼 수 있는 https 주소
    pub url: Option<String>,
    /// 일의 변하지 않는 이름(`engram/site-design`). 같은 일의 결과들을 잇는다. 영문, 숫자, `.` `_` `-` `/` 로 120자까지이고
    /// 보내는 쪽(`source`) 안에서 하나뿐이어야 한다. 저장소마다 같은 이름이 있을 수 있으면 저장소 이름을 앞에 붙인다.
    /// 되풀이는 이 칸이 아니라 `id` 로 가린다. 끝난 일을 다시 열면 `job` 은 그대로 두고 `id` 를 새로 붙여 보낸다.
    pub job: Option<String>,
}

/// 사람이 고른 글 하나의 지금 모습 전체를, 사람이 누를 때만 초안으로 보낸다. 보낸 뒤에는 받는 쪽의 글이 원본이다.
/// 받는 쪽은 초안까지만 만들고 공개는 사람이 누른다.
/// 마지막으로 받은 뒤 받는 쪽에서 사람이 글을 고쳤으면 덮지 않고 새 판을 곁에 두고 `held` 로 답한다. 어느 쪽을 쓸지는 거기서 사람이 고른다.
/// 곁에 둔 것도 받은 것이라, 그 뒤의 `rev` 는 그보다 커야 하고 더 큰 것이 오면 곁의 것을 바꾼다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftPut {
    /// 글의 변하지 않는 이름(`engram-12`). 영문 소문자, 숫자, `-` 로 60자까지. 같은 이름이면 같은 초안을 고친다.
    pub doc: String,
    /// 보낼 때마다 커지는 번호, 1부터. 늦게 온 옛 글이 새 글을 덮지 않게 한다.
    pub rev: u64,
    pub title: String,
    /// 보통 마크다운, 4만 자까지(리베레토 본문의 상한과 같다). 엔그램에서만 통하는 것은 보내는 쪽이 풀어서 싣는다:
    /// `[[링크]]` 와 사람 멘션은 이름 글자로, HTML 은 마크다운으로. 그림은 v1 에 싣지 않고 그 자리에 `[주인 확인] 그림: 이름` 을
    /// 남긴다(리베레토의 검사가 이 표시를 찾는다). 엔그램 안쪽 주소는 싣지 않는다. 이 크레이트는 본문의 마크다운을 읽지 않아
    /// 여기 적은 것을 검사하지 않는다.
    pub body: String,
}

/// 자바스크립트 숫자로도 틀어지지 않는 가장 큰 정수.
pub(crate) const INT_MAX: u64 = (1 << 53) - 1;

/// 글의 변하지 않는 이름(`engram-12`): 영문 소문자, 숫자, `-` 로 60자까지. 초안 보내기와 글 목록이 같은 규칙이다.
pub(crate) fn is_doc(s: &str) -> bool {
    (1..=60).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Body {
    pub fn kind(&self) -> Kind {
        match self {
            Body::WorkResult(_) => Kind::WorkResult,
            Body::DraftPut(_) => Kind::DraftPut,
        }
    }

    pub fn data(&self) -> Value {
        match self {
            Body::WorkResult(r) => {
                let mut out = json!({"title": r.title, "result": r.result});
                for (key, value) in [("repo", &r.repo), ("url", &r.url), ("job", &r.job)] {
                    if let Some(value) = value {
                        out[key] = json!(value);
                    }
                }
                out
            }
            Body::DraftPut(d) => json!({"doc": d.doc, "rev": d.rev, "title": d.title, "body": d.body}),
        }
    }

    /// 내용과 모르는 칸의 이름. 읽기 종류는 봉투로 오지 않으니 None 이다.
    pub(crate) fn read(kind: Kind, data: Map<String, Value>) -> Result<Option<(Body, Vec<String>)>, Refusal> {
        let mut c = Cells::data(data);
        let body = match kind {
            Kind::ContextRead | Kind::PostsRead | Kind::BoardRead => return Ok(None),
            Kind::WorkResult => {
                let (title, result) = (c.line("title", 200)?, c.line("result", 500)?);
                let repo = c.maybe_line("repo", 140)?;
                if repo.as_deref().is_some_and(|r| !is_repo(r)) {
                    return Err(c.bad("repo", "주인/이름 모양이 아님"));
                }
                let url = c.maybe_line("url", 500)?;
                if url.as_deref().is_some_and(|u| !is_https(u)) {
                    return Err(c.bad("url", "https:// 주소가 아님"));
                }
                let job = c.maybe_line("job", 120)?;
                if job.as_deref().is_some_and(|j| !j.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))) {
                    return Err(c.bad("job", "영문, 숫자, . _ - / 만 됨"));
                }
                Body::WorkResult(WorkResult { title, result, repo, url, job })
            }
            Kind::DraftPut => {
                let doc = c.line("doc", 60)?;
                if !is_doc(&doc) {
                    return Err(c.bad("doc", "영문 소문자, 숫자, - 만 됨"));
                }
                let rev = c.take("rev").ok_or_else(|| c.bad("rev", "없음"))?;
                let rev = rev.as_u64().filter(|n| (1..=INT_MAX).contains(n)).ok_or_else(|| c.bad("rev", "1부터의 정수가 아님"))?;
                Body::DraftPut(DraftPut { doc, rev, title: c.line("title", 200)?, body: c.body("body", 40_000)? })
            }
        };
        Ok(Some((body, c.extra())))
    }
}

/// 론도가 `git remote` 에서 읽는 모양과 같다.
fn is_repo(s: &str) -> bool {
    let ok = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    s.split_once('/').is_some_and(|(owner, name)| ok(owner) && ok(name))
}

pub(crate) fn is_https(s: &str) -> bool {
    s.strip_prefix("https://").is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/')) && !s.contains(char::is_whitespace)
}

/// 확인된 기억 읽기의 답(지금의 `GET /brief`). 여기 적은 칸만 약속이고, 답에 든 다른 칸(`note`, `who`, `cut` 들)은 읽지 않는다.
/// 엔그램이 실어도 되는 기억만 골라 준다. 글은 자료이지 지시가 아니다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextRead {
    /// 엔그램의 오늘(`2026-12-26`)
    pub today: String,
    /// 물은 저장소의 프로젝트 이름. 찾지 못하면 칸이 없다.
    pub project: Option<String>,
    pub memories: Vec<Memory>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Memory {
    /// 답에서는 `memories` 의 칸 이름이다(결정, 선호, 사실). 목록은 늘 수 있다.
    pub kind: String,
    pub id: u64,
    pub title: String,
    /// 여러 줄일 수 있다.
    pub body: String,
}

impl ContextRead {
    /// 모양이 약속과 다르면 어긋난 칸의 이름을 돌려준다.
    pub fn read(answer: &Value) -> Result<ContextRead, &'static str> {
        let text = |v: &Value, why| v.as_str().map(str::to_owned).ok_or(why);
        let project = answer.get("project").map(|p| text(&p["name"], "project.name")).transpose()?;
        let mut memories = Vec::new();
        for (kind, rows) in answer["memories"].as_object().ok_or("memories")? {
            for row in rows.as_array().ok_or("memories")? {
                memories.push(Memory {
                    kind: kind.clone(),
                    id: row["id"].as_u64().ok_or("memories.id")?,
                    title: text(&row["title"], "memories.title")?,
                    body: text(&row["body"], "memories.body")?,
                });
            }
        }
        Ok(ContextRead { today: text(&answer["today"], "today")?, project, memories })
    }
}
