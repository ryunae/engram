//! 별자리 읽기(새 화면 `/about`, 함수 `core.star_*`). 별은 영역이다. 지도(`/stars`), 별 하나의 판(`/star?id=` 또는 `?name=`),
//! 별 밖의 판(`/star?what=floating|memory`). 붙이기·떼기·나누기 같은 쓰기는 다음 판이다.

use engram_core::pg::{lit_bool, lit_str};

use crate::App;
use crate::args::{first, need_date, need_id, need_limit};
use crate::fail::{Q, R, bad};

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
}
