//! PM 연결의 읽기 둘과 쓰기 하나. 답과 본문의 모양은 `engram-link` 의 `pm` 머리말과 `contract/pm/` 예시가 정본이다.
//! 가릴 태그와 가린 영역은 누가 부르든 뺀다(주인도 PM 이 보는 그대로 본다).

use engram_core::json::{Value, dumps};
use engram_core::pg::lit_str;

use crate::App;
use crate::args::{need_id, need_limit};
use crate::fail::{D, Q, R, bad};
use crate::reads::hide_sql;

/// 점검 재료로 거슬러 볼 날 수의 기본과 상한.
const DAYS: i64 = 7;
const DAYS_TOP: i64 = 31;

impl App {
    pub async fn pm_projects(&self) -> R {
        self.sj(&format!("select core.pm_projects({})", hide_sql())).await
    }

    /// `id` 프로젝트 하나. `days` 는 기본 7, 1~31(벗어나면 가까운 끝).
    pub async fn pm_project(&self, q: &Q) -> R {
        let id = need_id(q)?;
        let days = need_limit(q, DAYS, DAYS_TOP, "days")?;
        self.sj(&format!("select core.pm_project({id}, {days}, {})", hide_sql())).await
    }

    /// 확정한 점검이나 정한 결정을 그 프로젝트의 작업일지에 한 줄 남긴다. 같은 `source_key` 와 같은 내용이면 `replayed: true` 이고
    /// 줄을 더하지 않는다. 틀린 칸은 400 과 칸 이름이다.
    pub async fn pm_record(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let via = self.via_prefix(self.actor(&d)?, &d)?;
        let sent = dumps(&Value::Dict(d), false, false);
        let r = engram_link::PmRecord::read(sent.as_bytes()).map_err(|e| bad(format!("{} {}", e.field, e.detail).trim().to_owned()))?;
        self.sj(&format!(
            "{via}select core.pm_record({w}, {}, {}, {}, {}, {}, {}, {})",
            lit_str(&r.source_key),
            r.project,
            lit_str(r.kind.name()),
            lit_str(&r.title),
            lit_str(&r.body),
            lit_str(&r.at),
            hide_sql()
        ))
        .await
    }
}
