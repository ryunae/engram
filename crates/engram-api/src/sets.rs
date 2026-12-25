//! 봇 묶음(마이그레이션 117, 함수 `core.set_*`). 주인 쓰기가 아닌 변경은 트리거가 이름표마다 10분 간격으로 묶는다.
//! 봇은 제 묶음에 왜와 어디서를 적고(`/sets/note`), 되돌리기(`/sets/revert`)는 주인이면 아무 묶음이나, 봇이면 제 묶음만 한다.

use std::sync::Arc;

use engram_core::pg::lit_opt;

use crate::App;
use crate::args::{first, need_id, need_int, need_limit, opt_int, opt_str};
use crate::fail::{D, Q, R, bad};

/// 목록 한 번에 실을 수.
const LIST_TOP: i64 = 200;
/// `days` 의 끝. 되돌리기가 7일이라 그 넘어는 볼 일이 드물다.
const DAYS_TOP: i64 = 31;

impl App {
    /// `POST /sets/revert` `{actor, id}`. 그 뒤 다른 쓰기가 고친 칸은 두고 `kept` 에 남긴다.
    pub async fn set_revert(self: &Arc<Self>, d: D) -> R {
        let w = self.writer(&d)?;
        let id = need_int(&d, "id")?;
        let owner = self.owner_actor().is_some_and(|o| !o.is_empty() && self.actor(&d).is_ok_and(|a| a == o));
        self.sj(&format!("select core.set_revert({w}, {id}, {owner})")).await
    }

    /// `POST /sets/note` `{actor, id?, why?, source?}`. id 가 없으면 그 이름표의 10분 안 묶음이다.
    pub async fn set_note(self: &Arc<Self>, d: D) -> R {
        let w = self.writer(&d)?;
        let id = opt_int(&d, "id")?.map_or("null".to_owned(), |n| n.to_string());
        self.sj(&format!("select core.set_note({w}, {id}, {}, {})", lit_opt(opt_str(&d, "why")?), lit_opt(opt_str(&d, "source")?))).await
    }

    /// `GET /sets?actor=&days=&limit=`: 마지막에 쓴 때가 늦은 묶음부터. days 가 있으면 오늘을 넣어 그 날 수 안에 쓴 것만.
    pub async fn sets(&self, q: &Q) -> R {
        let limit = need_limit(q, 50, LIST_TOP, "limit")?;
        let actor = match first(q, "actor") {
            None | Some("") => None,
            Some(a) if a.chars().count() <= 100 => Some(a),
            Some(_) => return Err(bad("actor 가 너무 김")),
        };
        let since = match first(q, "days") {
            None | Some("") => "null".to_owned(),
            Some(s) => match s.parse::<i64>() {
                Ok(n) if (1..=DAYS_TOP).contains(&n) => {
                    format!("((now() at time zone core.tz())::date - {})::timestamp at time zone core.tz()", n - 1)
                }
                _ => return Err(bad(format!("days 는 1~{DAYS_TOP}"))),
            },
        };
        self.sj(&format!("select core.set_list({}, {since}, {limit})", lit_opt(actor))).await
    }

    /// `GET /set?id=`: 묶음 하나와 바뀐 항목·연결.
    pub async fn set(&self, q: &Q) -> R {
        let id = need_id(q)?;
        self.sj(&format!("select core.set_get({id})")).await
    }
}
