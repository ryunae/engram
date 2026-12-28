//! 기억 화면 읽기(`/about/_memory`, 별자리 안). 옛 화면 `/memory` 의 기능을 옮겼다(2026-12-28). 새 화면의 `/memory` 는 이리로 보낸다.
//!
//! API 셋을 함께 부른다: `GET /memories?limit=500`(제안 먼저 오래된 것부터, 다음 확인한 기억 새것부터), `GET /brief?outside=1`
//! (다른 봇에게 줄 글, 바깥 문과 같이 거른다. 봇이 읽은 것으로 세지 않는다), `GET /brief/reads`(봇마다 마지막으로 읽은 때).
//! 뒤 둘은 못 읽어도 목록은 뜬다. 셋 다 읽기 범위라 봇도 본다(쓰기 단추는 사람에게만 그린다).
//!
//! 거르기는 주소의 `state`(proposal, confirmed), `kind`(선호, 결정, 사실, 절차), `area`(영역 이름), `by`(남긴 쪽)이고 화면이 한다
//! (옛 화면과 같다). `pick=1` 은 「모두 고르기」로, 짐작했거나 지시처럼 보이는 제안을 뺀 제안을 미리 고른다.
//! 받아들이기, 대체하며 받아들이기는 동작 표의 `memory_confirm`, `memory_replace`(사람만, `memory_write`), 버리기는 항목 화면과 같은
//! `item_trash` 다.

use std::collections::BTreeSet;

use engram_core::json::Value;
use jiff::Timestamp;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Chip, Doc, StarHead, StarsPage, Tab, Toast, You};
use crate::guard::Caller;
use crate::ledger::{get, id, list, s, truthy};
use crate::memory::{Bulk, Card, Filter, KINDS, Linked, Look, MemoryView, Read, solo_why};
use crate::views::item::PREFIX as ITEM;
use crate::views::proposal::who_of;
use crate::views::stars;
use crate::words;

pub const PATH: &str = "/about/_memory";
/// 옛 화면 주소. 새 화면에서는 [`PATH`] 로 보낸다.
pub const OLD_PATH: &str = "/memory";
/// 한 번에 읽는 기억 수(API 기본과 같다).
const LIMIT: usize = 500;

/// 화면이 받는 물음.
#[derive(Clone, Debug, Default)]
pub struct Ask<'a> {
    pub look: Look,
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
    /// 받아들인 수와 그사이 바뀌어 둔 수(`memory_confirmed`).
    pub n: Option<&'a str>,
    pub skip: Option<&'a str>,
    /// 버린 항목(`trashed`, 알림의 되살리기).
    pub item: Option<&'a str>,
}

/// 주소로 받는 알림 코드(쓰기가 끝나거나 거절되면 이 화면으로 돌아온다).
pub const DID_CODES: &[&str] = &["memory_confirmed", "memory_replaced", "trashed", "restored"];
pub const SAY_CODES: &[&str] = &[
    "memory_not_proposal",
    "memory_not_confirmed",
    "memory_none",
    "memory_too_many",
    "memory_self",
    "version_conflict",
    "not_found",
    "not_owner",
    "not_trashable",
    "in_trash",
    "not_in_trash",
    "own_only",
    "bad_form",
    "bad_token",
    "token_scope",
    "api_down",
    "api_timeout",
    "api_refused",
    "api_broken",
];

fn num(v: &Value, k: &str) -> usize {
    id(v, k).parse().unwrap_or(0)
}

fn digits(v: &str) -> bool {
    !v.is_empty() && v.len() <= 9 && v.bytes().all(|b| b.is_ascii_digit())
}

fn names(v: &Value, k: &str) -> Vec<String> {
    list(v, k).iter().map(|a| s(a, "name").to_owned()).filter(|n| !n.is_empty()).collect()
}

fn today_of(web: &Web) -> Date {
    web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date()
}

fn stamp(web: &Web, v: &Value, k: &str) -> Option<jiff::ZonedDateTime> {
    let t: Timestamp = s(v, k).parse().ok()?;
    Some(t.to_zoned_datetime(web.cfg.tz.clone()))
}

fn fail(e: &ApiFail) -> Doc {
    match e {
        ApiFail::Refused(404, _) => Doc::fail(404, "not_found", None),
        e => {
            let (code, why) = e.status();
            Doc::fail(code, why, None)
        }
    }
}

fn toast(ask: &Ask<'_>, back: &str) -> Option<Toast> {
    if let Some(code) = ask.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::mem_say(code).to_owned(), warn: true, undo: None });
    }
    let code = ask.did.and_then(|c| DID_CODES.iter().find(|x| **x == c))?;
    let count = |v: Option<&str>| v.filter(|v| digits(v)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    // 버린 것은 목록에서 빠지니 되살리기를 알림에 둔다(되살리면 이 화면으로 돌아온다)
    let undo = match *code {
        "trashed" => ask
            .item
            .filter(|v| digits(v))
            .and_then(|i| Act::new(find("item_restore"), &[i], false))
            .map(|a| a.with("back", Some(back.to_owned()))),
        _ => None,
    };
    Some(Toast { code, text: words::mem_did(code, count(ask.n), count(ask.skip)), warn: false, undo })
}

/// 이어진 기억 목록(`supersedes`, `superseded_by`, `like`).
fn linked(v: &Value, k: &str) -> Vec<Linked> {
    list(v, k)
        .iter()
        .filter(|x| !id(x, "id").is_empty())
        .map(|x| Linked {
            id: id(x, "id"),
            title: s(x, "title").to_owned(),
            href: format!("{ITEM}{}", id(x, "id")),
            confirmed: k != "like" || truthy(x, "confirmed"),
            replace: None,
        })
        .collect()
}

fn card(web: &Web, m: &Value, today: Date, look_q: &Option<String>, can: bool) -> Card {
    let props = get(m, "props").cloned().unwrap_or(Value::Null);
    let (cid, version) = (id(m, "id"), id(m, "version"));
    let confirmed = truthy(m, "confirmed");
    let body = s(m, "body").trim().to_owned();
    let from = s(&props, "출처").to_owned();
    let mut like = if confirmed { Vec::new() } else { linked(m, "like") };
    let supersedes = linked(m, "supersedes");
    // 비슷한 확인한 기억마다 「대체하며 받아들이기」. 이미 대체 연결이 있는 것은 그냥 받아들이기가 대체한다
    if can && !confirmed {
        for l in like.iter_mut().filter(|l| l.confirmed && !supersedes.iter().any(|o| o.id == l.id)) {
            l.replace = Act::new(find("memory_replace"), &[&cid], false)
                .map(|a| a.with("v", Some(version.clone())).with("to", Some(l.id.clone())).with("look", look_q.clone()));
        }
    }
    let by = s(m, "by").to_owned();
    let date = stamp(web, m, "occurred_at").map(|z| stars::day_text(z.date(), today));
    let accept = (can && !confirmed)
        .then(|| Act::new(find("memory_confirm"), &[], true))
        .flatten()
        .map(|a| a.with("m", Some(format!("{cid}-{version}"))).with("look", look_q.clone()));
    let back = match look_q {
        Some(q) => format!("{PATH}?{q}"),
        None => PATH.to_owned(),
    };
    let trash = can
        .then(|| Act::new(find("item_trash"), &[&cid], false))
        .flatten()
        .map(|a| a.with("v", Some(version.clone())).with("back", Some(back)));
    Card {
        href: format!("{ITEM}{cid}"),
        edit: format!("{ITEM}{cid}?edit=1"),
        title: s(m, "title").to_owned(),
        kind: s(&props, "종류").to_owned(),
        who: who_of(web, Some(&by)),
        by,
        date,
        areas: names(m, "areas"),
        project_only: matches!(get(&props, "프로젝트 전용"), Some(Value::Bool(true))).then(|| s(m, "project").to_owned()),
        pinned: matches!(get(&props, "고정"), Some(Value::Bool(true))),
        confirmed,
        hidden: truthy(m, "hidden"),
        solo: if confirmed { Vec::new() } else { solo_why(s(m, "title"), &body, &from) },
        from,
        body,
        supersedes,
        superseded_by: linked(m, "superseded_by"),
        like: std::mem::take(&mut like),
        accept,
        trash,
        picked: false,
        id: cid,
        version,
    }
}

/// 봇마다 마지막으로 읽은 때(`ops.brief_seen`). 토큰이 있는데 7일 넘게 안 읽은 봇은 `stale` 에 있다.
fn reads(web: &Web, v: &Value, today: Date) -> Vec<Read> {
    let stale: Vec<&str> = list(v, "stale").iter().filter_map(|x| if let Value::Str(a) = x { Some(a.as_str()) } else { None }).collect();
    list(v, "rows")
        .iter()
        .filter(|r| !s(r, "actor").is_empty())
        .map(|r| {
            let actor = s(r, "actor").to_owned();
            let last = stamp(web, r, "last_at")
                .map(|z| if z.date() == today { words::hm(z.hour(), z.minute()) } else { stars::day_text(z.date(), today) });
            Read {
                who: who_of(web, Some(&actor)),
                href: crate::views::bots::href_of(&actor),
                last,
                today: num(r, "today"),
                week: num(r, "week"),
                token: truthy(r, "token"),
                stale: stale.contains(&actor.as_str()),
                actor,
            }
        })
        .collect()
}

fn options(set: BTreeSet<String>) -> Vec<(String, String)> {
    set.into_iter().map(|v| (v.clone(), v)).collect()
}

pub async fn load(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let (list_got, brief, seen) = tokio::join!(
        web.api.get(b.clone(), format!("/memories?limit={LIMIT}")),
        web.api.get(b.clone(), "/brief?outside=1".to_owned()),
        web.api.get(b.clone(), "/brief/reads".to_owned()),
    );
    let got = match list_got {
        Ok(v) => v,
        Err(e) => return fail(&e),
    };
    let today = today_of(web);
    let look = &ask.look;
    let look_q = Some(look.query()).filter(|q| !q.is_empty());
    let can = you.can_write() && you.can(find("memory_confirm"));
    let all: Vec<Card> = list(&got, "items").iter().map(|m| card(web, m, today, &look_q, can)).collect();
    let total = num(&got, "total");
    let more = total.saturating_sub(all.len());

    // 고르기 칸의 값은 읽은 기억 모두에서(거른 뒤가 아니라)
    let (mut areas, mut bys) = (BTreeSet::new(), BTreeSet::new());
    for c in &all {
        areas.extend(c.areas.iter().cloned());
        bys.insert(c.by.clone());
    }
    bys.remove("");
    let keep = |c: &Card| {
        (look.kind.is_empty() || c.kind == look.kind)
            && (look.area.is_empty() || c.areas.contains(&look.area))
            && (look.by.is_empty() || c.by == look.by)
    };
    let narrowed: Vec<Card> = all.into_iter().filter(|c| keep(c)).collect();
    let (open_n, done_n) = (narrowed.iter().filter(|c| !c.confirmed).count(), narrowed.iter().filter(|c| c.confirmed).count());
    let (mut proposals, confirmed): (Vec<Card>, Vec<Card>) = narrowed.into_iter().partition(|c| !c.confirmed);
    let confirmed = if look.state == "proposal" { Vec::new() } else { confirmed };
    if look.state == "confirmed" {
        proposals.clear();
    }
    let all_n = proposals.iter().filter(|c| c.solo.is_empty()).count();
    let solo_n = proposals.len() - all_n;
    if look.pick {
        proposals.iter_mut().filter(|c| c.solo.is_empty()).for_each(|c| c.picked = true);
    }
    let bulk = (can && !proposals.is_empty()).then(|| Act::new(find("memory_confirm"), &[], true)).flatten().map(|act| Bulk {
        act: act.with("look", look_q.clone()),
        pick: (all_n > 0 && !look.pick).then(|| format!("{}#{}", look.href(PATH, Some("pick=1")), crate::role::SEC_MEM_PROPOSALS)),
        unpick: look.pick.then(|| format!("{}#{}", look.href(PATH, None), crate::role::SEC_MEM_PROPOSALS)),
        all: all_n,
        solo: solo_n,
    });

    let state_href = |state: &'static str| Look { state, pick: false, ..look.clone() }.href(PATH, None);
    let nav = vec![
        Chip {
            code: "all",
            label: words::MEM_ALL.to_owned(),
            count: Some(open_n + done_n),
            href: state_href(""),
            here: look.state.is_empty(),
        },
        Chip {
            code: "proposal",
            label: words::MEM_PROPOSALS.to_owned(),
            count: Some(open_n),
            href: state_href("proposal"),
            here: look.state == "proposal",
        },
        Chip {
            code: "confirmed",
            label: words::STARS_CONFIRMED.to_owned(),
            count: Some(done_n),
            href: state_href("confirmed"),
            here: look.state == "confirmed",
        },
    ];
    let filters = vec![
        Filter {
            name: "kind",
            label: words::MEM_KIND,
            opts: KINDS.iter().map(|k| ((*k).to_owned(), (*k).to_owned())).collect(),
            on: look.kind.clone(),
        },
        Filter { name: "area", label: words::MEM_AREA, opts: options(areas), on: look.area.clone() },
        Filter { name: "by", label: words::MEM_BY, opts: options(bys), on: look.by.clone() },
    ];
    let clear = look.narrowed().then(|| Look { state: look.state, ..Look::default() }.href(PATH, None));
    let brief = brief.ok().and_then(|v| engram_cli::render::render_brief(&v).ok()).map(|t| {
        // 이름표 줄은 화면이 부른 토큰의 것이라 다른 봇에게 줄 글에 맞지 않는다(옛 화면과 같이 뺀다)
        t.lines().filter(|l| !l.starts_with("- 이름표")).collect::<Vec<_>>().join("\n")
    });
    let view = MemoryView {
        look: look.clone(),
        filters,
        clear,
        proposals,
        confirmed,
        bulk,
        total,
        more,
        brief,
        reads: seen.ok().map(|v| reads(web, &v, today)),
    };

    let mut d = Doc::page(PATH, format!("{} | {}", words::STARS_MEMORY, words::STARS_TITLE), Tab::Stars, you);
    d.blocks.push(Block::Star(Box::new(StarHead {
        id: None,
        name: words::STARS_MEMORY.to_owned(),
        crumbs: vec![(words::STARS_TITLE.to_owned(), stars::PATH.to_owned())],
        // 수는 아래 확인 칩(모두, 제안, 확인함)에 있다
        counts: Vec::new(),
        note: None,
        split: None,
        split_open: None,
        fix_open: None,
        rename_open: None,
        merge_open: None,
        merged: None,
        chips: nav,
    })));
    d.blocks.push(Block::Memory(Box::new(view)));
    d.toast = toast(ask, &look.href(PATH, None));
    d.stars = Some(StarsPage { side: Some(format!("{}?part={}", stars::PATH, stars::PART)) });
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_have_words() {
        for c in SAY_CODES {
            assert!(!words::mem_say(c).is_empty(), "{c}");
        }
        assert_eq!(words::mem_did("memory_confirmed", 3, 1), "3개 받아들였습니다. 1개는 그사이 바뀌어 그대로 두었습니다.");
        assert_eq!(words::mem_did("memory_confirmed", 1, 0), "받아들였습니다.");
        assert!(digits("12") && !digits("1a") && !digits(""));
    }
}
