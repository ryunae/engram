//! 별자리 읽기(새 화면 `/about`, 함수 `core.star_*`). 별은 영역이다. 지도(`/stars`), 별 하나의 판(`/star?id=` 또는 `?name=`),
//! 별 밖의 판(`/star?what=floating|memory`). 쓰기는 나누기(`/stars/split`), 넘기기(`/stars/skip`), 고치기(`/stars/fix`: 떼기와
//! 옮기기), 이름 바꾸기(`/stars/rename`)이고 모두 주인만 한다(`App::owner`, DB 는 `engram.owner` 를 다시 본다).
//! 쓰기 하나가 묶음 하나라 `/sets/revert` 로 되돌린다. 붙이기·합치기·고정 바꾸기는 다음 판이다.

use std::sync::Arc;

use engram_core::json::{Value, dumps};
use engram_core::pg::{lit_bool, lit_str};

use crate::App;
use crate::args::{first, need_date, need_id, need_int, need_limit, need_str, opt_int};
use crate::fail::{D, Q, R, bad};

/// 고치기 한 번에 받는 항목과 별의 끝(DB 도 다시 본다).
const FIX_ITEMS: usize = 200;
const FIX_FROM: usize = 20;

/// 번호 목록 칸(`[1, 2]`). 비었거나 `top` 을 넘거나 번호가 아니면 400 이다.
fn ids(d: &D, k: &str, top: usize) -> R<String> {
    let Some(Value::List(l)) = d.get(k) else { return Err(bad(format!("{k} 는 번호 목록"))) };
    if l.is_empty() || l.len() > top {
        return Err(bad(format!("{k} 는 1~{top}개")));
    }
    let mut out = Vec::new();
    for v in l {
        match v {
            Value::Int(n) if !n.starts_with('-') && n != "0" && n.len() <= 18 => out.push(n.clone()),
            _ => return Err(bad(format!("{k} 는 번호 목록"))),
        }
    }
    Ok(format!("array[{}]::bigint[]", out.join(",")))
}

/// 노트 한 쪽의 기본과 끝.
const PAGE: i64 = 50;
const PAGE_TOP: i64 = 200;

/// `?day=` 가 있으면 그날을 오늘로 본다(시험과 지난 날 보기). 없으면 DB 의 오늘.
fn day_of(q: &Q) -> R<String> {
    Ok(match first(q, "day") {
        None | Some("") => "null".to_owned(),
        Some(_) => format!("{}::date", lit_str(need_date(q, "day")?)),
    })
}

/// 다음 쪽 표지 `마이크로초_id`(앞 쪽의 next). 없으면 첫 쪽이다.
fn cursor_of(q: &Q) -> R<(String, String)> {
    let Some(c) = first(q, "cursor").filter(|c| !c.is_empty()) else { return Ok(("null".to_owned(), "null".to_owned())) };
    let digits = |s: &str| !s.is_empty() && s.len() <= 18 && s.bytes().all(|b| b.is_ascii_digit());
    match c.split_once('_') {
        Some((at, id)) if digits(at) && digits(id) => {
            Ok((format!("'epoch'::timestamptz + {at} * interval '1 microsecond'"), id.to_owned()))
        }
        _ => Err(bad("cursor 는 앞 쪽의 next")),
    }
}

impl App {
    /// `GET /stars?day=`: 살아 있는 별마다 수, 떠 있는 것, 기억 수, 고정한 큰 별(설정 star_pins).
    pub async fn stars(&self, q: &Q) -> R {
        self.sj(&format!("select core.star_map({})", day_of(q)?)).await
    }

    /// `GET /star?id=|name=&own=1&cursor=&limit=&day=`: 별 하나의 판. `what=floating|memory` 면 별 밖의 판.
    pub async fn star(&self, q: &Q) -> R {
        let (before_at, before_id) = cursor_of(q)?;
        let limit = need_limit(q, PAGE, PAGE_TOP, "limit")?;
        let day = day_of(q)?;
        if let Some(what) = first(q, "what") {
            if !["floating", "memory"].contains(&what) {
                return Err(bad("what 은 floating, memory"));
            }
            return self.sj(&format!("select core.star_rest({}, {before_at}, {before_id}, {limit}, {day})", lit_str(what))).await;
        }
        let id = match (first(q, "id"), first(q, "name")) {
            (Some(_), _) => need_id(q)?.to_string(),
            // 이름은 지금 이름 그대로만 찾는다(옛 이름·별칭은 다음 판). 없으면 0 이라 not_found 로 끝난다
            (None, Some(n)) if !n.trim().is_empty() && n.chars().count() <= 200 => format!(
                "coalesce((select id from core.items where kind = 'project' and subkind = 'area' and title = {} order by id limit 1), 0)",
                lit_str(n)
            ),
            _ => return Err(bad("id 나 name 이 없음")),
        };
        let own = lit_bool(first(q, "own") == Some("1"));
        self.sj(&format!("select core.star_page({id}, {own}, {before_at}, {before_id}, {limit}, {day})")).await
    }

    /// `POST /stars/split` `{actor, id, name, pick: {ids?, types?, tags?}}`: 맨 위 별 id 의 아래 별 밖 노트 가운데 고른 것을
    /// 아래 별 name 에 붙인다(없으면 만든다). 나누기 하나가 묶음 하나라 `/sets/revert` 로 통째로 되돌린다(`core.star_split`).
    pub async fn star_split(self: &Arc<Self>, d: D) -> R {
        let w = self.owner(&d)?;
        let id = need_int(&d, "id")?;
        let name = need_str(&d, "name")?;
        let Some(pick @ Value::Dict(_)) = d.get("pick") else { return Err(bad("pick 은 객체")) };
        self.sj(&format!("select core.star_split({w}, {id}, {}, {}::jsonb, null)", lit_str(name), lit_str(&dumps(pick, true, false)))).await
    }

    /// `POST /stars/skip` `{actor, id}`: 나누기를 권하지 않게 넘긴다. 아래 별 밖 노트가 기준만큼 더 늘면 다시 권한다(`core.star_skip`).
    pub async fn star_skip(self: &Arc<Self>, d: D) -> R {
        let w = self.owner(&d)?;
        let id = need_int(&d, "id")?;
        self.sj(&format!("select core.star_skip({w}, {id})")).await
    }

    /// `POST /stars/fix` `{actor, items, from, to?, deep?}`: 항목 items 를 별 from 에서 떼고, to 가 있으면 그 별에 붙인다(옮기기).
    /// deep 이면 from 의 아래 별에서도 뗀다(별 판). 떼지 못한 항목은 skipped 에 남는다(`core.star_fix`).
    pub async fn star_fix(self: &Arc<Self>, d: D) -> R {
        let w = self.owner(&d)?;
        let items = ids(&d, "items", FIX_ITEMS)?;
        let from = ids(&d, "from", FIX_FROM)?;
        let to = opt_int(&d, "to")?.map_or_else(|| "null".to_owned(), |n| n.to_string());
        let deep = match d.get("deep") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            _ => return Err(bad("deep 은 참·거짓")),
        };
        self.sj(&format!("select core.star_fix({w}, {items}, {from}, {to}, {}, null)", lit_bool(deep))).await
    }

    /// `POST /stars/rename` `{actor, id, name}`: 별 이름을 바꾼다. 옛 이름은 별칭으로 남는다(`core.star_rename`).
    pub async fn star_rename(self: &Arc<Self>, d: D) -> R {
        let w = self.owner(&d)?;
        let id = need_int(&d, "id")?;
        let name = need_str(&d, "name")?;
        self.sj(&format!("select core.star_rename({w}, {id}, {})", lit_str(name))).await
    }
}
