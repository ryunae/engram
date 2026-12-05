//! 지우는 경로. 모두 `owner` 를 먼저 지나고, `apply` 가 JSON true 일 때만 지운다. 그 밖에는 미리 보기다.

use engram_core::json::{self, Value};
use engram_core::pg::{lit_bool, lit_str};
use engram_core::py;

use crate::App;
use crate::args::{crash, is_true, iso_date, need_int, need_reason, need_str, opt_int, opt_str};
use crate::fail::{D, Fail, R, bad};

impl App {
    pub async fn sj(&self, sql: &str) -> R {
        json::loads(&self.pg.scalar(sql).await?).map_err(crash("JSONDecodeError"))
    }

    /// 원문 하나와 거기서 태어난 것을 지운다.
    pub async fn purge(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let document_id = need_int(&d, "document_id")?;
        let reason = py::strip(need_str(&d, "reason")?).to_owned();
        if reason.is_empty() {
            return Err(bad("reason 가 없음"));
        }
        let run = async |apply: bool| {
            self.sj(&format!("select core.purge_document({w}, {document_id}, {}, {})", lit_str(&reason), lit_bool(apply))).await
        };
        match run(is_true(&d, "apply")).await {
            Err(Fail::Reject(code, _)) if code == "purge_entangled" => {
                let Value::Dict(mut look) = run(false).await? else { return Err(Fail::Crash("TypeError")) };
                let entangled = look.shift_remove("entangled").ok_or(Fail::Crash("KeyError"))?;
                Err(Fail::Reject(code, [("entangled".to_owned(), entangled)].into_iter().collect()))
            }
            done => done,
        }
    }

    /// 항목을 완전히 지운다. `contents` 가 true 면 프로젝트 안의 항목까지 지운다.
    pub async fn purge_item(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let item_id = need_int(&d, "id")?;
        let reason = need_reason(&d)?;
        let contents = match d.get("contents") {
            None => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(bad("contents 는 true/false")),
        };
        let inside = opt_int(&d, "inside")?.map_or("null".to_owned(), |n| n.to_string());
        self.sj(&format!(
            "select core.purge_item({w}, {item_id}, {}, {inside}, {}, {})",
            lit_bool(contents),
            lit_str(&reason),
            lit_bool(is_true(&d, "apply"))
        ))
        .await
    }

    /// 옛 변경 기록을 지운다. 지금 값은 그대로다. id 가 없으면 모든 항목이고 그때는 before 가 있어야 한다.
    pub async fn clear_history(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let reason = need_reason(&d)?;
        let item_id = opt_int(&d, "id")?;
        let before = opt_str(&d, "before")?;
        if before.is_some_and(|day| iso_date(day).is_none()) {
            return Err(bad("before 는 YYYY-MM-DD"));
        }
        if item_id.is_none() && before.is_none() {
            return Err(bad("id 나 before 가 있어야 해요"));
        }
        let cut = before.map_or("null".to_owned(), |day| format!("({}::date)::timestamp at time zone core.tz()", lit_str(day)));
        let id = item_id.map_or("null".to_owned(), |n| n.to_string());
        self.sj(&format!("select core.clear_history({w}, {id}, {cut}, {}, {})", lit_str(&reason), lit_bool(is_true(&d, "apply")))).await
    }

    /// 지금 본문에 없는 그림. `apply` 가 true 면 표식을 달고, 표식이 유예(마이그레이션 053 의 `core.image_keep`)를 넘긴 것을 지운다.
    pub async fn image_sweep(&self, d: D) -> R {
        self.owner(&d)?;
        self.sj(&self.sweep_sql(is_true(&d, "apply"))).await
    }

    pub fn sweep_sql(&self, apply: bool) -> String {
        format!("select core.image_sweep({}, {}, {})", lit_str(&self.me), self.epoch, lit_bool(apply))
    }

    /// 지금 본문에 없는 파일. 그림과 같은 규칙이다(`core.file_sweep`).
    pub async fn file_sweep(&self, d: D) -> R {
        self.owner(&d)?;
        self.sj(&self.file_sweep_sql(is_true(&d, "apply"))).await
    }

    pub fn file_sweep_sql(&self, apply: bool) -> String {
        format!("select core.file_sweep({}, {}, {})", lit_str(&self.me), self.epoch, lit_bool(apply))
    }

    pub async fn purge_switch(&self, d: D) -> R {
        self.owner(&d)?;
        let Some(Value::Bool(want)) = d.get("open") else { return Err(bad("open 은 true/false")) };
        let out = self.pg.scalar(&format!("select kb.set_purge_open({}, {}, {})", lit_str(&self.me), self.epoch, lit_bool(*want))).await?;
        Ok(Value::dict([("purge_open", Value::Bool(out == "t"))]))
    }
}
