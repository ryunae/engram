//! 바깥 모듈: 엔그램 밖에서 도는 시스템(론도, 리베레토)과 잇는 연결. 「연결」 화면(`/modules`)에서 켜고 끄며, 켜진 모듈은
//! 메뉴에 그 화면 칸(`/modules/<이름>`)이 생기고 끄면 사라진다. 끈 모듈의 정보는 지우지 않는다(다시 켜면 이어서 보인다).
//!
//! 모듈 하나는 [`ALL`] 의 한 줄이다. 엔그램에 받는 문(코어 모듈의 연결, `engram_core::module::Module::door`)이 있으면
//! 주인이 스위치로 켜고 끄고, 없으면 「준비 중」으로 보이기만 한다. 상태는 문의 API 머리(`GET /rondo`, 주인만)로 매번 읽는다.
//! - 꺼짐: 설정 `[modules] enabled` 에 없거나 스위치가 닫힘. 메뉴 칸이 없다.
//! - 연결 전: 스위치는 열렸는데 바깥 쪽이 아직 없다(론도는 그 연결의 토큰이 없음, 리베레토는 받는 주소나 토큰 파일이 없음).
//!   메뉴 칸은 경고 그림으로 남는다.
//! - 켜짐: 스위치가 열렸고 바깥과 이을 수 있다. 론도는 서버가 없어 끊김을 알 수 없으니 마지막으로 읽은 때만 보인다.
//!   리베레토는 엔그램이 보내는 쪽이라 보낸 글 수, 손볼 글 수, 마지막으로 보낸 때를 보인다(손볼 글이 있으면 메뉴 칸에 경고 그림).
//!
//! 모듈 화면에 무엇을 보일지는 각 모듈 프로젝트가 정한다. 엔그램은 들어올 자리와 지금 엔그램에 있는 정보만 그린다.
//! 새 모듈을 붙일 때: [`ALL`] 에 한 줄, `words` 에 이름과 하는 일, 받는 문이 생기면 코어 모듈(door)을 더하고 `door` 에 그 이름.
//! 화면은 공용 부품(카드 `parts::module_card`, 알림, 구역)으로만 그린다. 모듈이 보낸 HTML 은 받지 않는다.

use engram_core::json::Value;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::bearer;
use crate::doc::{Act, BoardHead, DoorView, LinkView, PostsHead, SendState};
use crate::guard::Caller;
use crate::icons::Icon;
use crate::views::proposal::when;
use crate::words;

/// 「연결」 화면. 모듈 하나의 화면은 `/modules/<이름>`, 스위치는 같은 주소의 POST(동작 `module`)다.
pub const PATH: &str = "/modules";
pub const PREFIX: &str = "/modules/";

#[derive(Debug)]
pub struct Outer {
    /// 주소와 설정에 쓰는 이름(`[a-z]+`). 받는 문이 있으면 그 코어 모듈 이름과 같다.
    pub name: &'static str,
    pub title: &'static str,
    /// 하는 일 한 줄.
    pub role: &'static str,
    pub icon: Icon,
    /// 엔그램 쪽 받는 문(코어 모듈 이름). 없으면 아직 켤 수 없다(준비 중).
    pub door: Option<&'static str>,
    /// 켜면 나가는 것. 받는 문이 갈 수를 알려 주면 뒤에 `N개` 를 붙인다.
    pub out: &'static str,
    /// 들어오는 것.
    pub incoming: &'static str,
    /// 지키는 규칙 한 줄(카드 아래).
    pub rule: &'static str,
}

/// 엔그램이 아는 바깥 모듈 전부. 차례는 「연결」 화면과 메뉴의 차례다.
pub const ALL: [Outer; 2] = [
    Outer {
        name: "rondo",
        title: words::RONDO,
        role: words::RONDO_ROLE,
        icon: Icon::Loop,
        door: Some("rondo"),
        out: words::RONDO_OUT,
        incoming: words::RONDO_IN,
        rule: words::RONDO_RULE,
    },
    Outer {
        name: "libretto",
        title: words::LIBRETTO,
        role: words::LIBRETTO_ROLE,
        icon: Icon::Book,
        door: Some("libretto"),
        out: words::LIBRETTO_OUT,
        incoming: words::LIBRETTO_IN,
        rule: words::LIBRETTO_RULE,
    },
];

pub fn find_outer(name: &str) -> Option<&'static Outer> {
    ALL.iter().find(|o| o.name == name)
}

pub fn href(name: &str) -> String {
    format!("{PREFIX}{name}")
}

/// 모듈 하나의 지금 상태.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    On,
    /// 켰지만 연결 전(론도는 토큰 없음, 리베레토는 받는 주소나 토큰 파일 없음).
    Waiting,
    Off,
    /// 받는 문이 아직 없다.
    Soon,
    /// 상태를 읽지 못했다(봇, 확인 못 한 기기, API 실패). 까닭 코드.
    Hidden(&'static str),
}

impl Link {
    pub fn code(self) -> &'static str {
        match self {
            Link::On => "on",
            Link::Waiting => "waiting",
            Link::Off => "off",
            Link::Soon => "soon",
            Link::Hidden(_) => "unknown",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Link::On => words::LINK_ON,
            Link::Waiting => words::LINK_WAITING,
            Link::Off => words::LINK_OFF,
            Link::Soon => words::SOON,
            Link::Hidden(_) => words::LINK_UNKNOWN,
        }
    }

    /// 메뉴에 그 모듈 칸이 있는가. 연결 전도 칸은 남는다(경고 그림).
    pub fn in_menu(self) -> bool {
        matches!(self, Link::On | Link::Waiting)
    }
}

/// 모듈 하나를 읽은 것.
#[derive(Clone, Debug)]
pub struct Status {
    pub outer: &'static Outer,
    /// 설정 `[modules] enabled` 에 그 받는 문이 있는가. 문이 없는 모듈은 거짓이다.
    pub built: bool,
    pub link: Link,
    /// 스위치와 연결 상태(주인만 읽는다). 읽지 못했거나 문이 없으면 없다.
    pub door: Option<DoorView>,
}

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match get(v, k) {
        Some(Value::Str(x)) => Some(x),
        _ => None,
    }
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

/// 토큰이 끝나는 날 가운데 가장 늦은 것(`12월 26일`, 올해가 아니면 `2027년 12월 26일`).
fn until(web: &Web, tokens: &[Value], today: Date) -> Option<String> {
    tokens
        .iter()
        .filter_map(|t| s(t, "expires_at")?.parse::<jiff::Timestamp>().ok())
        .max()
        .map(|t| words::date_short(t.to_zoned_datetime(web.cfg.tz.clone()).date(), today.year()))
}

/// 연결 상태(API `GET <머리>`)를 화면 값으로. 쓸 수 있는 사람이면 반대로 바꾸는 동작을 단다(돌아올 곳은 `back`).
pub fn door_view(web: &Web, name: &str, v: &Value, today: Date, can: bool, back: &str) -> DoorView {
    let open = matches!(get(v, "on"), Some(Value::Bool(true)));
    let act = if can {
        Act::new(find("module"), &[name], false)
            .map(|a| a.with("on", Some(if open { "0" } else { "1" }.to_owned())).with("back", Some(back.to_owned())))
    } else {
        None
    };
    let tokens = list(v, "tokens");
    // 보내는 연결(리베레토)은 토큰 목록 대신 보낼 준비(ready)와 보낸 줄의 수를 준다
    let send = matches!(get(v, "ready"), Some(Value::Bool(_))).then(|| {
        let count = |k: &str| match get(v, "counts").and_then(|c| get(c, k)) {
            Some(Value::Int(n)) => n.parse().unwrap_or(0),
            _ => 0,
        };
        SendState {
            ready: matches!(get(v, "ready"), Some(Value::Bool(true))),
            site: s(v, "site").map(str::to_owned),
            token: matches!(get(v, "token"), Some(Value::Bool(true))),
            done: count("done"),
            fix: count("retry") + count("off") + count("stopped"),
            sending: count("sending"),
            last_done: when(web, s(v, "last_done"), today),
            posts: get(v, "reads").and_then(|r| get(r, crate::views::libretto::POSTS_KIND)).map(|p| posts_head(web, p, today)),
        }
    });
    DoorView {
        open,
        at: when(web, s(v, "at"), today),
        marked: match get(v, "marked") {
            Some(Value::Int(n)) => n.parse().ok(),
            _ => None,
        },
        tokens: tokens.len(),
        until: until(web, tokens, today),
        last_read: when(web, s(v, "last_read"), today),
        act,
        send,
        board: get(v, "reads").and_then(|r| get(r, crate::views::rondo::BOARD_KIND)).map(|b| board_head(web, b, today)),
    }
}

/// 읽어 온 작업 목록의 머리(`reads` 의 한 칸). 「론도」 칸도 같은 머리를 쓴다.
pub fn board_head(web: &Web, b: &Value, today: Date) -> BoardHead {
    let n = |v: Option<&Value>| match v {
        Some(Value::Int(n)) => n.parse().unwrap_or(0),
        _ => 0,
    };
    BoardHead {
        count: n(get(b, "count")),
        me: n(get(b, "groups").and_then(|g| get(g, "me"))),
        read_at: when(web, s(b, "read_at"), today),
        error: s(b, "error").filter(|e| !e.is_empty()).map(str::to_owned),
        status: match get(b, "status") {
            Some(Value::Int(n)) => n.parse().ok(),
            _ => None,
        },
        detail: s(b, "detail").filter(|e| !e.is_empty()).map(str::to_owned),
        reading: matches!(get(b, "reading"), Some(Value::Bool(true))),
    }
}

/// 읽어 온 글 목록의 머리(`reads` 의 한 칸).
fn posts_head(web: &Web, p: &Value, today: Date) -> PostsHead {
    let n = |k: &str| match get(p, k) {
        Some(Value::Int(n)) => n.parse().unwrap_or(0),
        _ => 0,
    };
    PostsHead {
        count: n("count"),
        held: n("held"),
        read_at: when(web, s(p, "read_at"), today),
        error: s(p, "error").filter(|e| !e.is_empty()).map(str::to_owned),
        reading: matches!(get(p, "reading"), Some(Value::Bool(true))),
    }
}

fn link_of(d: &DoorView) -> Link {
    match (d.open, &d.send, d.tokens) {
        (false, _, _) => Link::Off,
        (true, Some(s), _) if s.ready => Link::On,
        (true, Some(_), _) | (true, None, 0) => Link::Waiting,
        (true, None, _) => Link::On,
    }
}

/// 모듈 하나를 읽는다. 상태는 주인만인 읽기라 봇과 확인하지 못한 기기는 읽지 않는다(`door_hidden`).
pub async fn read_one(web: &Web, who: &Caller, o: &'static Outer, today: Date, back: &str) -> Status {
    let Some(name) = o.door else { return Status { outer: o, built: false, link: Link::Soon, door: None } };
    let Some(head) = web.cfg.modules.iter().find(|m| m.name == name && m.on).and_then(|m| m.door) else {
        return Status { outer: o, built: false, link: Link::Off, door: None };
    };
    let b = bearer(who, || web.cfg.owner_token());
    if who.is_bot() || b.is_none() {
        return Status { outer: o, built: true, link: Link::Hidden("door_hidden"), door: None };
    }
    let can = crate::doc::You::of(who).can_write();
    match web.api.get(b, head.to_owned()).await {
        Ok(v) => {
            let d = door_view(web, name, &v, today, can, back);
            Status { outer: o, built: true, link: link_of(&d), door: Some(d) }
        }
        Err(e) => Status { outer: o, built: true, link: Link::Hidden(e.status().1), door: None },
    }
}

/// 모듈 모두(「연결」 화면).
pub async fn read(web: &Web, who: &Caller, today: Date) -> Vec<Status> {
    let mut out = Vec::with_capacity(ALL.len());
    for o in &ALL {
        out.push(read_one(web, who, o, today, PATH).await);
    }
    out
}

/// 메뉴의 모듈 칸 하나.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModTab {
    pub name: &'static str,
    pub title: &'static str,
    pub icon: Icon,
    pub href: String,
    /// 연결 전이거나 손볼 글(멈춘 보내기, 곁에 둔 새 글)이 있거나 글 목록이나 작업 목록을 못 읽었다: 칸에 경고 그림.
    pub warn: bool,
}

/// 손볼 글 수(보내는 연결만): 멈춘 보내기와, 리베레토에서 골라야 하는 글(곁에 둔 새 글).
fn fix_count(st: &Status) -> usize {
    st.door.as_ref().and_then(|d| d.send.as_ref()).map_or(0, |s| s.fix + s.posts.as_ref().map_or(0, |p| p.held))
}

/// 리베레토에서 글 목록을, 론도 작업실에서 작업 목록을 마지막으로 묻다가 못 읽었다.
fn posts_failed(st: &Status) -> bool {
    st.door.as_ref().and_then(|d| d.send.as_ref()).and_then(|s| s.posts.as_ref()).is_some_and(|p| p.error.is_some())
        || st.door.as_ref().and_then(|d| d.board.as_ref()).is_some_and(|b| b.error.is_some() && !b.reading)
}

pub fn tab_of(st: &Status) -> Option<ModTab> {
    st.link.in_menu().then(|| ModTab {
        name: st.outer.name,
        title: st.outer.title,
        icon: st.outer.icon,
        href: href(st.outer.name),
        warn: st.link == Link::Waiting || fix_count(st) > 0 || posts_failed(st),
    })
}

/// 메뉴의 모듈 칸(켜진 모듈만). 받는 문이 있고 설정에 있는 모듈만 읽는다(없으면 API 를 부르지 않는다).
pub async fn menu(web: &Web, who: &Caller) -> Vec<ModTab> {
    let any = ALL.iter().any(|o| o.door.is_some_and(|n| web.cfg.modules.iter().any(|m| m.name == n && m.on)));
    if !any || who.is_bot() {
        return Vec::new();
    }
    let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
    read(web, who, today).await.iter().filter_map(tab_of).collect()
}

/// 「연결」 화면의 카드(`head` 가 거짓) 또는 모듈 화면의 머리(참). 칸 줄은 지금 엔그램에 있는 정보만 쓴다.
pub fn view(st: &Status, head: bool) -> LinkView {
    let o = st.outer;
    let mut fields: Vec<(&'static str, String)> = Vec::new();
    match (&st.door, st.link) {
        (Some(DoorView { send: Some(sv), open, at, .. }), _) => {
            fields.push((if *open { words::F_OUT } else { words::F_OUT_IF }, o.out.to_owned()));
            if *open {
                fields.push((words::F_IN, o.incoming.to_owned()));
            }
            fields.push((words::F_SITE, sv.site.clone().unwrap_or_else(|| words::NOT_SET.to_owned())));
            fields.push((words::F_TOKEN, if sv.token { words::HAVE } else { words::NONE }.to_owned()));
            fields.push((words::F_SENT_COUNT, words::lib_count(sv.done)));
            fields.push((words::F_LAST_SENT, sv.last_done.clone().unwrap_or_else(|| words::NONE_YET.to_owned())));
            let fix = fix_count(st);
            if fix > 0 {
                fields.push((words::F_FIX, words::lib_count(fix)));
            }
            if *open {
                let p = sv.posts.clone().unwrap_or_default();
                fields.push((words::F_POSTS, words::lib_posts_count(p.count, p.read_at.as_deref())));
            }
            if let Some(at) = at {
                fields.push((words::F_AT, at.clone()));
            }
        }
        (Some(d), _) => {
            let out = d.marked.map_or_else(|| o.out.to_owned(), |n| format!("{} {n}개", o.out));
            fields.push((if d.open { words::F_OUT } else { words::F_OUT_IF }, out));
            if d.open {
                fields.push((words::F_IN, o.incoming.to_owned()));
            }
            fields.push((words::F_TOKEN, words::tokens_text(d.tokens, d.until.as_deref())));
            fields.push((words::F_LAST, d.last_read.clone().unwrap_or_else(|| words::NONE_YET.to_owned())));
            if d.open || d.board.is_some() {
                fields.push((words::F_BOARD, d.board.as_ref().map_or_else(|| words::NONE_YET.to_owned(), |b| words::board_field(b, head))));
            }
            if let Some(at) = &d.at {
                fields.push((words::F_AT, at.clone()));
            }
        }
        (None, Link::Soon) => {
            fields.push((words::F_OUT_IF, o.out.to_owned()));
            fields.push((words::F_DOOR, words::door_soon(o.title)));
        }
        (None, Link::Off) if !st.built => fields.push((words::F_DOOR, words::NOT_ENABLED.to_owned())),
        _ => {}
    }
    LinkView {
        name: o.name,
        title: o.title,
        role: o.role,
        icon: o.icon,
        link: st.link,
        href: href(o.name),
        door: st.door.clone(),
        fields,
        rule: o.rule,
        head,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn door(open: bool, tokens: usize) -> DoorView {
        DoorView { open, at: None, marked: Some(2), tokens, until: None, last_read: None, act: None, send: None, board: None }
    }

    fn sender(open: bool, ready: bool, fix: usize) -> DoorView {
        let send = SendState { ready, site: Some("https://example.com".into()), token: ready, fix, ..SendState::default() };
        DoorView { marked: None, send: Some(send), ..door(open, 0) }
    }

    #[test]
    fn state_follows_the_switch_and_the_token() {
        assert_eq!(link_of(&door(false, 1)), Link::Off);
        assert_eq!(link_of(&door(true, 0)), Link::Waiting);
        assert_eq!(link_of(&door(true, 1)), Link::On);
        // 보내는 연결은 토큰 목록이 아니라 보낼 준비(받는 주소와 토큰 파일)로 가른다
        assert_eq!(link_of(&sender(false, true, 0)), Link::Off);
        assert_eq!(link_of(&sender(true, false, 0)), Link::Waiting);
        assert_eq!(link_of(&sender(true, true, 0)), Link::On);
        assert!(Link::On.in_menu() && Link::Waiting.in_menu());
        assert!(!Link::Off.in_menu() && !Link::Soon.in_menu() && !Link::Hidden("door_hidden").in_menu());
    }

    #[test]
    fn names_are_unique_and_fit_the_address() {
        for (i, o) in ALL.iter().enumerate() {
            assert!(!o.name.is_empty() && o.name.bytes().all(|b| b.is_ascii_lowercase()), "{}", o.name);
            assert!(ALL.iter().skip(i + 1).all(|x| x.name != o.name), "{}", o.name);
            assert_eq!(find_outer(o.name).map(|x| x.name), Some(o.name));
        }
        assert!(find_outer("nope").is_none());
    }

    #[test]
    fn cards_show_only_what_engram_has() {
        let rondo = &ALL[0];
        let st = Status { outer: rondo, built: true, link: Link::Waiting, door: Some(door(true, 0)) };
        let v = view(&st, false);
        assert_eq!(v.fields[0], (words::F_OUT, format!("{} 2개", words::RONDO_OUT)));
        assert!(v.fields.contains(&(words::F_TOKEN, words::NONE.to_owned())));
        let lib = Status { outer: &ALL[1], built: true, link: Link::On, door: Some(sender(true, true, 2)) };
        let v = view(&lib, false);
        assert!(v.door.is_some());
        assert!(v.fields.contains(&(words::F_SITE, "https://example.com".to_owned())), "{:?}", v.fields);
        assert!(v.fields.contains(&(words::F_TOKEN, words::HAVE.to_owned())), "토큰은 있는지만 보인다");
        assert!(v.fields.contains(&(words::F_FIX, "2개".to_owned())));
        assert!(tab_of(&lib).is_some_and(|t| t.warn), "손볼 글이 있으면 메뉴 칸에 경고 그림");
        let calm = Status { door: Some(sender(true, true, 0)), ..lib };
        assert!(tab_of(&calm).is_some_and(|t| !t.warn));
        // 론도: 작업 목록을 못 읽으면 칸 줄에 까닭, 메뉴 칸에 경고 그림. 읽는 중이면 아직 경고하지 않는다
        let failed = BoardHead { count: 3, error: Some("status_503".into()), status: Some(503), ..BoardHead::default() };
        let st =
            Status { outer: rondo, built: true, link: Link::On, door: Some(DoorView { board: Some(failed.clone()), ..door(true, 1) }) };
        let v = view(&st, false);
        assert!(v.fields.contains(&(words::F_BOARD, words::BOARD_BLOCKED.to_owned())), "{:?}", v.fields);
        // 론도 화면 머리는 아래 알림이 까닭을 말하니 칸 줄에는 되풀이하지 않는다
        assert!(view(&st, true).fields.contains(&(words::F_BOARD, words::NONE_YET.to_owned())));
        assert!(tab_of(&st).is_some_and(|t| t.warn));
        let reading = BoardHead { reading: true, ..failed };
        let st = Status { door: Some(DoorView { board: Some(reading), ..door(true, 1) }), ..st };
        assert!(tab_of(&st).is_some_and(|t| !t.warn));
    }
}
