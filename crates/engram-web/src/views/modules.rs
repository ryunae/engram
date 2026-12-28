//! 연결(`/modules`)과 바깥 모듈 하나의 화면(`/modules/<이름>`). 모듈마다의 상태는 `outer` 가 읽는다.
//!
//! - 연결: 바깥 모듈마다 카드 하나(상태, 스위치, 오가는 것, 토큰, 마지막 읽음, 그 화면 열기, 규칙), 그 아래 안쪽 모듈 목록.
//!   스위치는 주인 기기에서만 누른다(동작 `module`, 같은 주소의 POST). 받는 문이 없는 모듈(리베레토)은 스위치 없이 「준비 중」.
//! - 모듈 화면: 머리 카드(「연결 설정」으로), 상태 알림(꺼짐, 연결 전, 준비 중, 설정에 없음), 그 모듈 프로젝트가 채울 자리,
//!   지금 엔그램에 있는 정보(론도: 작업실에서 읽어 온 작업 목록 `views::rondo`, 론도가 읽는 기억 API `GET /rondo/memories`, 주인만.
//!   리베레토: 손볼 글, 나온 글과 읽음,
//!   보낸 글, `views::libretto`). 끈 모듈의 주소도 열리고 꺼졌다고만 알린다.
//! - 화면에 무엇을 더 그릴지는 각 모듈 프로젝트가 정한다. 여기에는 엔그램이 이미 가진 정보만 둔다.

use engram_core::json::Value;

use crate::Web;
use crate::api::bearer;
use crate::doc::{Block, Doc, Group, Kind, Level, Notice, Row, Section, Style, Tab, Toast, You};
use crate::guard::Caller;
use crate::outer::{self, Link, Outer, PATH, PREFIX, Status};
use crate::words;

/// 모듈 화면의 기억 목록이 한 번에 보이는 수. 나머지는 수만 적는다.
const MEMS: usize = 50;

/// 주소로 받는 알림 코드. 켜고 끄기가 끝나거나 거절되면 연결 화면이나 그 모듈 화면으로 돌아온다(`module` 은 그 이름).
pub const DID_CODES: &[&str] = &["door_open", "door_shut", "door_same", "lib_cancelled"];
pub const SAY_CODES: &[&str] = &[
    "not_door",
    "door_owner",
    "bad_form",
    "human_only",
    "api_down",
    "api_timeout",
    "api_refused",
    "api_broken",
    "send_busy",
    "send_closed",
    "not_found",
    "not_owner",
];

pub struct Ask<'a> {
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
    pub module: Option<&'a str>,
    /// 사람이 HTML 한 쪽을 새로 열었다(다시 읽기, .md, .json 이 아님). 리베레토 화면은 이때 글 목록을 먼저 물어 본다.
    pub fresh: bool,
}

/// `/modules/rondo`, `/modules/rondo.md` 의 모듈. 모르는 이름이면 없다.
pub fn outer_of(path: &str) -> Option<&'static Outer> {
    let rest = path.strip_prefix(PREFIX)?;
    let name = rest.strip_suffix(".md").or_else(|| rest.strip_suffix(".json")).unwrap_or(rest);
    outer::find_outer(name)
}

fn toast(ask: &Ask<'_>) -> Option<Toast> {
    let title = ask.module.and_then(outer::find_outer).map_or("", |o| o.title);
    if let Some(code) = ask.did.and_then(|c| DID_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::did(code, title), warn: false, undo: None });
    }
    ask.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)).map(|code| Toast {
        code,
        text: words::reason(code).to_owned(),
        warn: true,
        undo: None,
    })
}

fn note(level: Level, code: &'static str, text: String, link: Option<(&str, &str)>) -> Block {
    Block::Notice(Notice { level, code, text, link: link.map(|(t, h)| (t.to_owned(), h.to_owned())) })
}

fn today(web: &Web) -> jiff::civil::Date {
    web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date()
}

/// 「연결」 화면.
pub async fn list(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    let all = outer::read(web, who, today(web)).await;
    let mut d = Doc::page(PATH, words::LINKS_TITLE, Tab::Links, You::of(who));
    d.cards = true;
    d.mods = Some(all.iter().filter_map(outer::tab_of).collect());
    for st in &all {
        d.blocks.push(Block::Module(Box::new(outer::view(st, false))));
    }
    let inner: Vec<_> = web.cfg.modules.iter().filter(|m| m.door.is_none()).cloned().collect();
    if !inner.is_empty() {
        d.blocks.push(Block::Modules(inner));
    }
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.toast = toast(ask);
    d
}

/// 론도가 읽는 기억(론도 토큰의 `/memories` 와 같은 목록). 번호, 제목, 태그만 온다.
async fn rondo_memories(web: &Web, who: &Caller) -> Block {
    let b = bearer(who, || web.cfg.owner_token());
    let v = match web.api.get(b, "/rondo/memories".to_owned()).await {
        Ok(v) => v,
        Err(e) => {
            let code = e.status().1;
            return note(Level::Warn, code, words::reason(code).to_owned(), None);
        }
    };
    let (total, items) = match &v {
        Value::Dict(m) => (
            match m.get("total") {
                Some(Value::Int(n)) => n.parse().unwrap_or(0),
                _ => 0,
            },
            match m.get("items") {
                Some(Value::List(l)) => l.as_slice(),
                _ => &[],
            },
        ),
        _ => (0, &[][..]),
    };
    let rows: Vec<Row> = items
        .iter()
        .take(MEMS)
        .filter_map(|x| {
            let Value::Dict(m) = x else { return None };
            let id = match m.get("id") {
                Some(Value::Int(n)) => n.clone(),
                _ => return None,
            };
            let title = match m.get("title") {
                Some(Value::Str(t)) => t.clone(),
                _ => String::new(),
            };
            let mut r = Row::new(Kind::Note, title);
            r.href = Some(format!("{}{id}", crate::views::item::PREFIX));
            if let Some(Value::List(tags)) = m.get("tags") {
                let shown: Vec<String> = tags
                    .iter()
                    .filter_map(|t| match t {
                        Value::Str(t) if t != engram_core::module::RONDO_TAG && t != "지식" => Some(t.clone()),
                        _ => None,
                    })
                    .take(3)
                    .collect();
                if !shown.is_empty() {
                    r.meta.push(shown.join(", "));
                }
            }
            r.id = Some(id);
            Some(r)
        })
        .collect();
    let more = total.max(rows.len()) - rows.len();
    Block::Section(Section {
        role: "rondo-memories",
        title: words::RONDO_MEMS,
        note: None,
        style: Style::List,
        groups: vec![Group { label: None, rows }],
        empty: words::RONDO_MEMS_EMPTY,
        more,
        next: None,
        more_href: None,
    })
}

/// 모듈 화면의 상태 알림. 켜져 있으면 없다.
fn state_note(st: &Status) -> Option<Block> {
    let o = st.outer;
    match st.link {
        Link::On | Link::Hidden(_) => None,
        Link::Waiting => {
            let text = match st.door.as_ref().and_then(|d| d.send.as_ref()) {
                Some(s) => words::libretto_waiting_note(s.site.is_some(), s.token),
                None => words::link_waiting_note(o.name, o.title),
            };
            Some(note(Level::Warn, "link_waiting", text, Some((words::LINK_WAITING_GO, PATH))))
        }
        Link::Off if st.built => Some(note(Level::Info, "link_off", words::link_off_note(o.title), Some((words::LINK_OFF_GO, PATH)))),
        Link::Off => Some(note(Level::Info, "module_not_enabled", words::link_not_enabled(o.name, o.title), None)),
        Link::Soon => Some(note(Level::Info, "module_soon", words::link_soon_note(o.title), None)),
    }
}

/// 바깥 모듈 하나의 화면.
pub async fn one(web: &Web, who: &Caller, o: &'static Outer, ask: &Ask<'_>) -> Doc {
    let all = outer::read(web, who, today(web)).await;
    let st = all.iter().find(|x| x.outer.name == o.name).cloned().expect("outer::read reads every module");
    let mut d = Doc::page(outer::href(o.name), o.title, Tab::Module(o.name), You::of(who));
    d.mods = Some(all.iter().filter_map(outer::tab_of).collect());
    d.blocks.push(Block::Module(Box::new(outer::view(&st, true))));
    d.blocks.extend(state_note(&st));
    if st.link.in_menu() {
        if o.name == crate::views::libretto::MODULE {
            let (blocks, reading) = crate::views::libretto::module_blocks(web, who, ask.fresh).await;
            d.blocks.extend(blocks);
            // 글 목록을 읽는 동안만 잠시 뒤 다시 읽는다(다 읽으면 다시 읽은 쪽에 poll 이 없어 멈춘다)
            if reading {
                d.poll = Some(crate::views::libretto::POSTS_POLL);
            }
        }
        if o.name == crate::views::rondo::MODULE {
            let ((blocks, reading), mems) = tokio::join!(crate::views::rondo::board_blocks(web, who, ask.fresh), rondo_memories(web, who));
            d.blocks.extend(blocks);
            d.blocks.push(mems);
            // 작업 목록을 읽는 동안만 잠시 뒤 다시 읽는다
            if reading {
                d.poll = Some(crate::views::rondo::BOARD_POLL);
            }
        }
    }
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.toast = toast(ask);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_addresses() {
        assert_eq!(outer_of("/modules/rondo").map(|o| o.name), Some("rondo"));
        assert_eq!(outer_of("/modules/libretto.md").map(|o| o.name), Some("libretto"));
        assert_eq!(outer_of("/modules/rondo.json").map(|o| o.name), Some("rondo"));
        assert!(outer_of("/modules/nope").is_none());
        assert!(outer_of("/modules/").is_none());
        assert!(outer_of("/modulesx/rondo").is_none());
    }
}
