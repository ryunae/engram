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

use BotLimit as L;
use Method::{Delete, Post};

/// 화면 설계 정리의 동작 표 그대로. 바꾸면 시험(`actions_table_matches_design`)도 바꾼다.
pub const ACTIONS: &[Action] = &[
    act("write", Post, "/items", Who::Both, L::None, words::ACT_WRITE),
    act("edit", Post, "/items/{id}", Who::Both, L::NoNoteBody, words::ACT_EDIT),
    act("star_add", Post, "/items/{id}/stars", Who::Both, L::None, words::ACT_STAR_ADD),
    act("star_remove", Delete, "/items/{id}/stars/{star}", Who::Both, L::None, words::ACT_STAR_REMOVE),
    act("star_make", Post, "/about", Who::Human, L::SuggestOnly, words::ACT_STAR_MAKE),
    act("star_merge", Post, "/about/{star}/merge", Who::Human, L::SuggestOnly, words::ACT_STAR_MERGE),
    act("star_rename", Post, "/about/{star}/rename", Who::Human, L::SuggestOnly, words::ACT_STAR_RENAME),
    act("star_delete", Delete, "/about/{star}", Who::Human, L::SuggestOnly, words::ACT_STAR_DELETE),
    act("star_pin", Post, "/about/{star}/pin", Who::Human, L::None, words::ACT_STAR_PIN),
    act("star_unpin", Delete, "/about/{star}/pin", Who::Human, L::None, words::ACT_STAR_UNPIN),
    act("task_done", Post, "/tasks/{id}/done", Who::Both, L::None, words::ACT_TASK_DONE),
    act("task_drop", Post, "/tasks/{id}/drop", Who::Both, L::None, words::ACT_TASK_DROP),
    act("delegate", Post, "/delegations", Who::Human, L::None, words::ACT_DELEGATE),
    act("propose", Post, "/proposals", Who::Bot, L::None, words::ACT_PROPOSE),
    act("accept", Post, "/proposals/{id}/accept", Who::Human, L::None, words::ACT_ACCEPT),
    act("reject", Post, "/proposals/{id}/reject", Who::Human, L::None, words::ACT_REJECT),
    act("later", Post, "/proposals/{id}/later", Who::Human, L::None, words::ACT_LATER),
    act("revert_change", Post, "/changes/{id}/revert", Who::Both, L::OwnOnly, words::ACT_REVERT),
    act("revert_set", Post, "/sets/{id}/revert", Who::Both, L::OwnOnly, words::ACT_REVERT_SET),
    act("bot_trust", Post, "/bots/{bot}/trust", Who::Human, L::None, words::ACT_BOT_TRUST),
    act("module", Post, "/modules/{name}", Who::Human, L::None, words::ACT_MODULE),
];

pub fn find(name: &str) -> &'static Action {
    ACTIONS.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("동작 표에 {name} 이 없음"))
}

/// 할 수 있는가. 거절이면 (코드, 까닭)이다. 처리기가 있는지 보기 전에 본다.
pub fn gate(action: &Action, who: &Caller, door: Door, headers: &axum::http::HeaderMap) -> Result<(), (u16, &'static str)> {
    match (action.who, who) {
        (Who::Human, Caller::Bot { .. }) => return Err((403, "human_only")),
        (Who::Bot, c) if c.human() => return Err((403, "bot_only")),
        _ => {}
    }
    if who.human() {
        // 고치기 기기 확인(옛 화면의 edit_devices)을 옮기기 전에는 serve 문은 보기만이다
        if matches!(who, Caller::Device { .. }) {
            return Err((403, "device_read_only"));
        }
        if !same_origin_write(headers, door) {
            return Err((403, "bad_origin"));
        }
    }
    Ok(())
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
    // 처리기는 5c 부터 붙는다. 그 전까지는 검사만 하고 만들지 않았다고 답한다
    let fmt = Format::pick(&path, req.headers()).0;
    crate::views::not_built(&web, action, fmt)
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
                "star_make",
                "star_merge",
                "star_rename",
                "star_delete",
                "star_pin",
                "star_unpin",
                "delegate",
                "accept",
                "reject",
                "later",
                "bot_trust",
                "module"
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
        assert_eq!(find("star_remove").path_with(&["7", "travel"]).as_deref(), Some("/items/7/stars/travel"));
        assert_eq!(find("accept").path_with(&["../x"]), None);
        assert_eq!(find("accept").path_with(&[]), None);
        assert_eq!(find("accept").path_with(&["1", "2"]), None);
        assert_eq!(find("write").path_with(&[]).as_deref(), Some("/items"));
    }

    #[test]
    fn gate_blocks_bots_from_human_actions_before_anything_else() {
        let bot = Caller::Bot { token: "t".into() };
        let mut h = axum::http::HeaderMap::new();
        assert_eq!(gate(find("accept"), &bot, Door::Local, &h), Err((403, "human_only")));
        assert_eq!(gate(find("module"), &bot, Door::Served, &h), Err((403, "human_only")));
        assert_eq!(gate(find("propose"), &Caller::Owner, Door::Local, &h), Err((403, "bot_only")));
        assert_eq!(gate(find("task_done"), &bot, Door::Local, &h), Ok(()));
        assert_eq!(gate(find("accept"), &Caller::Owner, Door::Local, &h), Err((403, "bad_origin")));
        h.insert("host", "127.0.0.1:8772".parse().unwrap());
        h.insert("origin", "http://127.0.0.1:8772".parse().unwrap());
        assert_eq!(gate(find("accept"), &Caller::Owner, Door::Local, &h), Ok(()));
        assert_eq!(
            gate(find("accept"), &Caller::Device { ip: std::net::Ipv4Addr::new(100, 64, 0, 2).to_string() }, Door::Served, &h),
            Err((403, "device_read_only"))
        );
    }
}
