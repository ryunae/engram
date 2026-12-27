//! 리베레토의 글 목록 읽기(`posts.read.v1`). 엔그램이 묻고 리베레토가 답한다. 답을 읽어 화면에 쓸 모양으로 고르는 것까지가
//! 이 크레이트의 일이고, 묻기(HTTP)와 저장은 쓰는 쪽이 한다.
//!
//! # 묻기
//! 보내기와 같은 연결 주소에 `GET`, 머리 `Authorization: Bearer <토큰>`. 봉투와 물음 칸은 없다. 실패는 보내기의 답과 같은 꼴
//! (404 `connection_off`, 401 `bad_token`, 503 `store_down`)이고 [`crate::next`] 로 가른다. 목록을 다 읽지 못하면 일부만 주지 않고
//! 실패로 답한다. 그래서 읽는 쪽은 실패하면 마지막으로 받은 목록을 그대로 둔다.
//!
//! # 답(200)
//! ```json
//! {"from": "2026-12-26", "to": "2026-12-28", "posts": [{"doc": "engram-12", "rev": 3, "state": "editing", "title": "...",
//!   "page": "https://.../first-puer/", "admin": "https://.../admin/posts/first-puer/", "published": "2026-12-27T14:00:00+09:00",
//!   "edited": "2026-12-28T09:10:00+09:00", "held": true, "blanks": ["쓴 방법"], "opens": 12}]}
//! ```
//! - `from`, `to`: 읽음 수(`opens`)를 센 날(`YYYY-MM-DD`, 받는 쪽의 날짜). 둘 다 셈에 든다. 한 번도 센 적이 없으면 둘 다 오늘이다.
//! - `posts`: 글 하나에 한 줄, 차례는 약속하지 않는다. 같은 `doc` 은 두 줄이 될 수 없다. 같은 `page` 는 두 줄일 수 있다(내린 글과
//!   같은 주소로 다른 글을 공개함).
//! - `state`: [`PostState`]. 모르는 이름이면 목록 전체를 받지 않는다(새 상태는 새 판이다).
//! - `doc`, `rev`: 엔그램이 보낸 초안의 이름과 마지막으로 받은 번호. 리베레토에서 쓴 글이면 null 이다. `rev` 는 `doc` 이 있을 때만.
//! - `title`: 빈 글자일 수 있다(제목 없이 저장한 초안, 남은 글이 없는 `dropped`). 200자까지 한 줄.
//! - `page`, `admin`: 공개 주소와 어드민 주소. 등록해 둔 연결의 주소 안의 https 주소만 남기고 나머지는 버린다(글은 남는다).
//! - `published`, `edited`: RFC 3339 의 때(시간대 포함). 사이트에 떠 있지 않으면 `published` 는 null.
//! - `held`: 엔그램이 보낸 새 판을 덮지 않고 곁에 둠. `blanks`: 공개 전에 채울 칸의 이름(화면에 그대로 쓴다).
//! - `opens`: `from` 부터 `to` 까지 연 횟수. 사이트에 떠 있지 않으면 null.
//!
//! 없어도 되는 칸은 없거나 null 이면 같고, `held` 가 없으면 거짓, `blanks` 가 없으면 빈 목록이다. 여기 적지 않은 칸은 읽지 않는다.
//! 칸의 꼴이 틀리면(글자 자리에 숫자 등) 목록 전체를 받지 않는다. 받은 글자는 자료이고 화면은 글자로만 그린다.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::kinds::{INT_MAX, is_doc};
use crate::receive::is_time;
use crate::send::inside;
use crate::{Code, Refusal};

/// 답 하나의 상한(바이트). 글 하나가 400바이트쯤이라 [`POSTS_MOST`] 편이 든다.
pub const POSTS_MAX: usize = 1024 * 1024;
/// 글 수의 상한.
pub const POSTS_MOST: usize = 2000;
const TITLE: usize = 200;
const BLANK: usize = 40;
const BLANKS: usize = 20;

/// 글 하나의 상태.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PostState {
    /// 초안. 공개 전이다.
    Draft,
    /// 공개를 눌러 사이트에 올라가는 중.
    Going,
    /// 공개.
    Published,
    /// 공개한 글에 아직 내지 않은 고친 초안이 있다. 공개한 글은 그대로 떠 있다.
    Editing,
    /// 어드민에서 버림. 받은 `doc` 은 버려도 목록에 남는다.
    Dropped,
}

impl PostState {
    pub const ALL: [PostState; 5] = [PostState::Draft, PostState::Going, PostState::Published, PostState::Editing, PostState::Dropped];

    pub fn name(self) -> &'static str {
        match self {
            PostState::Draft => "draft",
            PostState::Going => "going",
            PostState::Published => "published",
            PostState::Editing => "editing",
            PostState::Dropped => "dropped",
        }
    }

    pub fn of(name: &str) -> Option<PostState> {
        PostState::ALL.into_iter().find(|s| s.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Post {
    pub doc: Option<String>,
    pub rev: Option<u64>,
    pub state: PostState,
    /// 빈 글자일 수 있다.
    pub title: String,
    /// 공개 주소(등록한 연결 주소 안의 것만).
    pub page: Option<String>,
    /// 어드민 주소(등록한 연결 주소 안의 것만).
    pub admin: Option<String>,
    pub published: Option<String>,
    pub edited: Option<String>,
    pub held: bool,
    pub blanks: Vec<String>,
    pub opens: Option<u64>,
}

/// 글 목록 읽기의 답.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostsRead {
    pub from: String,
    pub to: String,
    pub posts: Vec<Post>,
}

fn bad(field: impl Into<String>, why: impl Into<String>) -> Refusal {
    Refusal { code: Code::BadData, field: field.into(), detail: why.into() }
}

/// 한 줄 글자. 줄바꿈과 제어 글자가 없다.
fn one_line(s: &str) -> bool {
    !s.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

/// `YYYY-MM-DD` 인 날.
fn is_date(s: &str) -> bool {
    s.len() == 10 && is_time(&format!("{s}T00:00:00Z"))
}

/// 칸 하나를 꺼낸다. 없거나 null 이면 None.
fn take(m: &mut Map<String, Value>, key: &str) -> Option<Value> {
    m.remove(key).filter(|v| !v.is_null())
}

/// 글 한 줄의 칸들.
struct Row<'a> {
    at: String,
    map: Map<String, Value>,
    site: &'a str,
}

impl Row<'_> {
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

    fn int(&mut self, key: &str) -> Result<Option<u64>, Refusal> {
        match take(&mut self.map, key) {
            None => Ok(None),
            Some(v) => v.as_u64().filter(|n| *n <= INT_MAX).map(Some).ok_or_else(|| self.bad(key, "0부터의 정수가 아님")),
        }
    }

    fn time(&mut self, key: &str) -> Result<Option<String>, Refusal> {
        let t = self.text(key)?;
        if t.as_deref().is_some_and(|t| !is_time(t)) {
            return Err(self.bad(key, "2026-12-27T14:00:00+09:00 같은 모양이 아님"));
        }
        Ok(t)
    }

    /// 주소. 꼴이 글자가 아니면 거절하고, 등록한 주소 밖이면 버린다.
    fn link(&mut self, key: &str) -> Result<Option<String>, Refusal> {
        let site = self.site;
        Ok(self.text(key)?.filter(|u| inside(site, u)))
    }

    fn read(mut self) -> Result<Post, Refusal> {
        let doc = self.text("doc")?;
        if doc.as_deref().is_some_and(|d| !is_doc(d)) {
            return Err(self.bad("doc", "영문 소문자, 숫자, - 로 60자까지가 아님"));
        }
        let rev = self.int("rev")?;
        if rev == Some(0) {
            return Err(self.bad("rev", "1부터의 정수가 아님"));
        }
        if rev.is_some() && doc.is_none() {
            return Err(self.bad("rev", "doc 없이 rev 가 있음"));
        }
        let state = self.text("state")?.ok_or_else(|| self.bad("state", "없음"))?;
        let state = PostState::of(&state).ok_or_else(|| self.bad("state", "draft, going, published, editing, dropped 가 아님"))?;
        let title = self.text("title")?.unwrap_or_default();
        let now = title.chars().count();
        if now > TITLE {
            return Err(self.bad("title", format!("{TITLE}자까지. 지금 {now}자")));
        }
        if !one_line(&title) {
            return Err(self.bad("title", "한 줄이 아님"));
        }
        let (page, admin) = (self.link("page")?, self.link("admin")?);
        let (published, edited) = (self.time("published")?, self.time("edited")?);
        let held = match take(&mut self.map, "held") {
            None => false,
            Some(Value::Bool(b)) => b,
            Some(_) => return Err(self.bad("held", "참 거짓이 아님")),
        };
        let blanks = match take(&mut self.map, "blanks") {
            None => Vec::new(),
            Some(Value::Array(list)) => {
                if list.len() > BLANKS {
                    return Err(self.bad("blanks", format!("{BLANKS}개까지. 지금 {}개", list.len())));
                }
                let mut out = Vec::with_capacity(list.len());
                for v in list {
                    match v {
                        Value::String(s) if !s.trim().is_empty() && s.chars().count() <= BLANK && one_line(&s) => out.push(s),
                        _ => return Err(self.bad("blanks", format!("칸 이름은 {BLANK}자까지의 한 줄 글자"))),
                    }
                }
                out
            }
            Some(_) => return Err(self.bad("blanks", "목록이 아님")),
        };
        let opens = self.int("opens")?;
        Ok(Post { doc, rev, state, title, page, admin, published, edited, held, blanks, opens })
    }
}

impl PostsRead {
    /// 답(200 의 몸)을 읽는다. `site` 는 등록해 둔 연결의 주소(`https://example.com`, 끝에 `/` 없이)이고, 주소 칸은 그 안의 것만 남긴다.
    /// 거절하면 목록 전체를 받지 않은 것이다(마지막 목록을 그대로 둔다). `field` 는 `posts.3.state` 처럼 어긋난 칸이다.
    pub fn read(raw: &[u8], site: &str) -> Result<PostsRead, Refusal> {
        if raw.len() > POSTS_MAX {
            return Err(Refusal { code: Code::TooLarge, field: String::new(), detail: format!("{}KB 까지", POSTS_MAX / 1024) });
        }
        let root: Value = serde_json::from_slice(raw).map_err(|_| Refusal {
            code: Code::BadJson,
            field: String::new(),
            detail: "JSON 이 아님".into(),
        })?;
        let Value::Object(mut map) = root else { return Err(bad("", "JSON 객체가 아님")) };
        let mut day = |key: &str| match take(&mut map, key) {
            Some(Value::String(d)) if is_date(&d) => Ok(d),
            Some(_) => Err(bad(key, "2026-12-27 같은 날이 아님")),
            None => Err(bad(key, "없음")),
        };
        let (from, to) = (day("from")?, day("to")?);
        if from > to {
            return Err(bad("from", "to 보다 늦음"));
        }
        let list = match take(&mut map, "posts") {
            Some(Value::Array(list)) => list,
            Some(_) => return Err(bad("posts", "목록이 아님")),
            None => return Err(bad("posts", "없음")),
        };
        if list.len() > POSTS_MOST {
            return Err(bad("posts", format!("{POSTS_MOST}편까지. 지금 {}편", list.len())));
        }
        let mut posts = Vec::with_capacity(list.len());
        let mut docs = HashSet::new();
        for (i, v) in list.into_iter().enumerate() {
            let at = format!("posts.{i}");
            let Value::Object(map) = v else { return Err(bad(at, "JSON 객체가 아님")) };
            let post = Row { at: at.clone(), map, site }.read()?;
            if let Some(d) = &post.doc
                && !docs.insert(d.clone())
            {
                return Err(bad(format!("{at}.doc"), "같은 doc 이 두 줄"));
            }
            posts.push(post);
        }
        Ok(PostsRead { from, to, posts })
    }

    /// 읽은 그대로 다시 적은 것(모든 칸, 없는 값은 null). 쓰는 쪽은 이것을 저장하고, 정본 예시의 기대값도 이 모양이다.
    pub fn data(&self) -> Value {
        let posts: Vec<Value> = self
            .posts
            .iter()
            .map(|p| {
                json!({
                    "doc": p.doc, "rev": p.rev, "state": p.state.name(), "title": p.title, "page": p.page, "admin": p.admin,
                    "published": p.published, "edited": p.edited, "held": p.held, "blanks": p.blanks, "opens": p.opens,
                })
            })
            .collect();
        json!({"from": self.from, "to": self.to, "posts": posts})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        for ok in ["2026-12-26", "2028-02-29"] {
            assert!(is_date(ok), "{ok}");
        }
        for bad in ["", "2026-12-26T00:00:00Z", "2026-2-1", "2026-02-30", "26-12-26", "2026-12-26 "] {
            assert!(!is_date(bad), "{bad}");
        }
    }
}
