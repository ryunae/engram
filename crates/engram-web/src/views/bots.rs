//! 봇(`/bots`, `/bots/{봇}`, 화면 8). API `GET /sets`(7일 묶음), `GET /activity`(7일 건수와 마지막 때),
//! `GET /proposals`(열린 제안)를 함께 부른다.
//!
//! - 봇마다 카드 하나: 배지, 이름, 하는 일(`[web.bots."이름표"] role`), 상태(하는 중, 나를 기다림, 쉬는 중), 오늘 한 일,
//!   최근 묶음(묶음 화면으로, 되돌리기), 지키는 규칙 한 줄. 맨 아래 「연결」 화면으로 가는 안내 한 줄.
//! - 모듈 목록과 론도 스위치는 「연결」 화면(`/modules`, `views::modules`)으로 옮겼다. 옛 주소로 온 사람이 길을 잃지 않게 안내를 둔다.
//! - 차례: 하는 중, 나를 기다림, 마지막에 쓴 때가 늦은 봇. 설정에만 있고 7일 동안 안 쓴 봇은 맨 뒤.
//! - 「막힘」, 「응답 없음」은 맡긴 일(다음 판)이 생기면 더한다. 종류별 권한 표도 다음 판이다.

use std::collections::BTreeMap;

use engram_core::json::Value;
use jiff::Timestamp;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, BotCard, BotState, Doc, Kind, Row, Tab, Toast, Who, You};
use crate::guard::Caller;
use crate::views::proposal::{when, who_of};
use crate::words;

pub const PATH: &str = "/bots";
pub const PREFIX: &str = "/bots/";
/// 묶음은 7일 안의 것만 되돌린다. 화면도 그만큼 본다.
pub const DAYS: u8 = 7;
/// 목록 카드 하나에 보이는 묶음 수.
const CARD_SETS: usize = 3;
/// 봇 하나 화면의 묶음 수.
const ONE_SETS: usize = 50;
/// 목록이 한 번에 읽는 묶음 수(API 끝).
const LIST_SETS: usize = 200;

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

fn int(v: &Value, k: &str) -> Option<String> {
    match get(v, k) {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

fn count(v: &Value, k: &str) -> usize {
    int(v, k).and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn truthy(v: &Value, k: &str) -> bool {
    matches!(get(v, k), Some(Value::Bool(true)))
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

fn stamp(v: &Value, k: &str) -> Option<Timestamp> {
    s(v, k)?.parse().ok()
}

/// 주소에 넣는 이름표. 글자, 숫자, `-`, `_`, `.` 말고는 퍼센트로 싼다.
pub fn href_of(actor: &str) -> String {
    let mut out = String::from(PREFIX);
    for b in actor.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// 주소의 이름표(`/bots/claude-code`, `/bots/claude-code.md`). 비었거나 100자를 넘거나 `/`·제어 글자가 있으면 없다.
pub fn actor_of(path: &str) -> Option<String> {
    let rest = path.strip_prefix(PREFIX)?;
    let raw = rest.strip_suffix(".md").or_else(|| rest.strip_suffix(".json")).unwrap_or(rest);
    let a = engram_core::url::unquote(raw);
    (!a.is_empty() && a.chars().count() <= 100 && !a.chars().any(|c| c == '/' || c.is_control())).then_some(a)
}

/// 줄의 시각 칸: 오늘이면 시각, 어제, 그 앞은 날만(`22일`, 묶음은 7일 안의 것만 보인다).
fn short_when(web: &Web, at: Option<&str>, today: Date) -> Option<String> {
    let t: Timestamp = at?.parse().ok()?;
    let d = t.to_zoned_datetime(web.cfg.tz.clone()).date();
    match d.since(today).ok().map(|s| s.get_days()) {
        Some(0) | Some(-1) => when(web, at, today),
        _ => Some(words::day_of_month(d)),
    }
}

/// 묶음 줄 하나. 제목은 봇이 적은 왜, 없으면 앞의 항목 제목들이다. 되돌릴 수 있으면 되돌리기를 단다(`back` 으로 돌아온다).
pub fn set_row(web: &Web, set: &Value, today: Date, back: &str) -> Row {
    let id = int(set, "id").unwrap_or_default();
    let titles: Vec<&str> =
        list(set, "titles").iter().filter_map(|t| if let Value::Str(x) = t { Some(x.as_str()) } else { None }).collect();
    let title = match s(set, "why").filter(|w| !w.is_empty()) {
        Some(w) => w.to_owned(),
        None if !titles.is_empty() => words::clip(&titles.join(", "), 60),
        None => words::set_title(&id),
    };
    let mut r = Row::new(Kind::Changes, title);
    r.time = short_when(web, s(set, "last_at"), today);
    r.who = who_of(web, s(set, "actor"));
    r.meta.push(words::set_counts(count(set, "items"), count(set, "made"), count(set, "links")));
    let reverted = s(set, "reverted_at").is_some();
    if reverted {
        r.meta.push(words::REVERTED.to_owned());
    } else if truthy(set, "live") {
        r.meta.push(words::BOT_LIVE.to_owned());
    }
    r.done = reverted;
    if !id.is_empty() {
        r.href = Some(format!("{}{id}", crate::views::set::PREFIX));
        if truthy(set, "can_revert") {
            r.acts.extend(Act::new(find("revert_set"), &[&id], false).map(|a| a.with("back", Some(back.to_owned()))));
        }
        r.id = Some(id);
    }
    r
}

/// 이름표마다 모은 것.
#[derive(Default)]
struct Seen {
    sets: Vec<Value>,
    total_sets: usize,
    today: usize,
    last: Option<Timestamp>,
    asks: usize,
    live: bool,
}

fn card(web: &Web, actor: &str, seen: &Seen, today: Date, show: usize, href: Option<String>, back: &str) -> BotCard {
    let b = web.cfg.bot(actor);
    let state = if seen.live {
        BotState::Live
    } else if seen.asks > 0 {
        BotState::Waiting
    } else {
        BotState::Resting
    };
    // 카드가 이미 봇 이름을 보이니 줄마다 다시 쓰지 않는다
    let sets: Vec<Row> = seen
        .sets
        .iter()
        .take(show)
        .map(|x| {
            let mut r = set_row(web, x, today, back);
            r.who = None;
            r
        })
        .collect();
    let last = seen.last.map(|t| t.to_string());
    BotCard {
        actor: actor.to_owned(),
        who: Who::Bot { actor: actor.to_owned(), name: b.name, badge: b.badge },
        role: b.role,
        state,
        today: seen.today,
        last: when(web, last.as_deref(), today),
        more: seen.total_sets.saturating_sub(sets.len()),
        sets,
        href,
        asks: seen.asks,
        rule: words::BOT_RULE,
    }
}

fn fail(e: &ApiFail) -> Doc {
    let (code, why) = e.status();
    Doc::fail(code, why, None)
}

/// 주소로 받는 알림 코드. 되돌리기가 끝나거나 거절되면 이 화면으로 돌아온다.
pub const DID_CODES: &[&str] = &["set_reverted", "set_partly"];
pub const SAY_CODES: &[&str] = &[
    "set_reverted",
    "set_too_old",
    "merge_later",
    "own_only",
    "not_found",
    "bad_form",
    "api_down",
    "api_timeout",
    "api_refused",
    "api_broken",
];

pub struct Ask<'a> {
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
}

fn toast(ask: &Ask<'_>) -> Option<Toast> {
    if let Some(code) = ask.did.and_then(|c| DID_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::did(code, ""), warn: false, undo: None });
    }
    ask.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)).map(|code| Toast {
        code,
        text: words::reason(code).to_owned(),
        warn: true,
        undo: None,
    })
}

/// `actor` 가 있으면 그 봇 하나, 없으면 모두.
pub async fn load(web: &Web, who: &Caller, actor: Option<&str>, ask: &Ask<'_>) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
    let sets_q = match actor {
        Some(a) => format!("/sets?days={DAYS}&limit={ONE_SETS}&actor={}", engram_core::py::quote_plus(a)),
        None => format!("/sets?days={DAYS}&limit={LIST_SETS}"),
    };
    let act_q = match actor {
        Some(a) => format!("/activity?days={DAYS}&per_actor=1&actor={}", engram_core::py::quote_plus(a)),
        None => format!("/activity?days={DAYS}&per_actor=1"),
    };
    let api = &web.api;
    let (sets, act, open) =
        tokio::join!(api.get(b.clone(), sets_q), api.get(b.clone(), act_q), api.get(b.clone(), "/proposals?limit=200".to_owned()));
    let (sets, act, open) = match (sets, act, open) {
        (Ok(a), Ok(b), Ok(c)) => (a, b, c),
        (a, b, c) => {
            let first = [a.err(), b.err(), c.err()].into_iter().flatten().next();
            return first.as_ref().map_or_else(|| Doc::fail(502, "api_broken", None), fail);
        }
    };
    let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
    let keep = |a: &str| !web.cfg.is_owner(a) && actor.is_none_or(|x| x == a);
    for x in list(&sets, "rows") {
        let Some(a) = s(x, "actor").filter(|a| keep(a)) else { continue };
        let e = seen.entry(a.to_owned()).or_default();
        e.live |= truthy(x, "live") && s(x, "reverted_at").is_none();
        e.total_sets += 1;
        e.sets.push(x.clone());
        let t = stamp(x, "last_at");
        e.last = e.last.max(t);
    }
    let rows = match &act {
        Value::List(l) => l.as_slice(),
        _ => &[],
    };
    for g in rows {
        let Some(a) = s(g, "actor").filter(|a| keep(a)) else { continue };
        let e = seen.entry(a.to_owned()).or_default();
        e.today = count(g, "today");
        e.last = e.last.max(stamp(g, "last_at"));
    }
    for p in list(&open, "rows") {
        if let Some(a) = s(p, "actor").filter(|a| keep(a)) {
            seen.entry(a.to_owned()).or_default().asks += 1;
        }
    }
    let you = You::of(who);
    let mut d = match actor {
        Some(a) => {
            let name = web.cfg.bot(a).name;
            let mut d = Doc::page(href_of(a), format!("{name} | {}", words::BOTS_TITLE), Tab::Bots, you);
            let one = seen.remove(a).unwrap_or_default();
            d.blocks.push(Block::Bot(Box::new(card(web, a, &one, today, ONE_SETS, None, &href_of(a)))));
            d
        }
        None => {
            // 설정에만 있는 봇도 보인다(7일 동안 안 썼으면 쉬는 중, 맨 뒤)
            for a in web.cfg.bots.keys() {
                if keep(a) {
                    seen.entry(a.clone()).or_default();
                }
            }
            let mut list: Vec<(&String, &Seen)> = seen.iter().collect();
            list.sort_by_key(|(a, x)| (!x.live, x.asks == 0, std::cmp::Reverse(x.last), (*a).clone()));
            let mut d = Doc::page(PATH, words::BOTS_TITLE, Tab::Bots, you);
            d.cards = true;
            for (a, x) in list {
                d.blocks.push(Block::Bot(Box::new(card(web, a, x, today, CARD_SETS, Some(href_of(a)), PATH))));
            }
            if d.blocks.is_empty() {
                d.blocks.push(Block::Notice(crate::doc::Notice {
                    level: crate::doc::Level::Info,
                    code: "no_bots",
                    text: words::EMPTY_BOTS.to_owned(),
                    link: None,
                }));
            }
            // 모듈 목록과 론도 스위치가 있던 자리. 옛 주소로 온 사람이 연결 화면을 찾게 한다
            d.blocks.push(Block::Notice(crate::doc::Notice {
                level: crate::doc::Level::Info,
                code: "modules_moved",
                text: words::MODULES_MOVED.to_owned(),
                link: Some((words::MODULES_MOVED_GO.to_owned(), crate::outer::PATH.to_owned())),
            }));
            d
        }
    };
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.toast = toast(ask);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actor_names_go_through_the_address() {
        assert_eq!(href_of("claude-code"), "/bots/claude-code");
        assert_eq!(href_of("봇(개발)"), "/bots/%EB%B4%87%28%EA%B0%9C%EB%B0%9C%29");
        assert_eq!(actor_of("/bots/claude-code.md").as_deref(), Some("claude-code"));
        assert_eq!(actor_of(&href_of("봇(개발)")).as_deref(), Some("봇(개발)"));
        assert_eq!(actor_of("/bots/a%2Fb"), None);
        assert_eq!(actor_of("/bots/"), None);
        assert_eq!(actor_of("/bots/a%0Ab"), None);
    }
}
