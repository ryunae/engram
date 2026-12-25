//! 일반 제안(마이그레이션 116, 함수 `core.propose`, `core.proposal_*`). 봇이 항목 하나에 바꿀 것을 남기고
//! 주인이 받아들이기, 그대로 두기, 나중에를 고른다. 기억 제안은 접수가 같은 문장에서 만든다(`core.capture_proposals`).
//! 고르기는 지우는 길처럼 주인 이름표만 한다(`App::owner`). 받아들이면 그 항목을 고친 것이라 검색에 다시 싣는다.

use std::sync::Arc;

use engram_core::json::{Value, dumps};
use engram_core::pg::{lit_opt, lit_str};

use crate::App;
use crate::args::{first, need_id, need_int, need_limit, need_str, opt_int, opt_str};
use crate::fail::{D, Q, R, bad};
use crate::value::{dict_of, int_of};

/// 목록 한 번에 실을 수.
const LIST_TOP: i64 = 200;

fn change_of(d: &D) -> R<Option<Value>> {
    match d.get("change") {
        None | Some(Value::Null) => Ok(None),
        Some(v @ Value::Dict(_)) => Ok(Some(v.clone())),
        Some(_) => Err(bad("change 는 객체")),
    }
}

impl App {
    /// `POST /proposals` `{actor, item_id, kind, change, why?, source_key?}`. 태그 이름은 합친 옛 이름이면 새 이름으로 바꿔 남긴다.
    pub async fn propose(self: &Arc<Self>, d: D) -> R {
        let w = self.writer(&d)?;
        let item = need_int(&d, "item_id")?;
        let kind = need_str(&d, "kind")?;
        let mut change = change_of(&d)?.unwrap_or_else(|| Value::Dict(Default::default()));
        if kind == "tags"
            && let Value::Dict(m) = &mut change
        {
            let names = self.renamed_tags().await?;
            for k in ["add", "remove"] {
                if let Some(Value::List(l)) = m.get_mut(k) {
                    for t in l.iter_mut() {
                        if let Value::Str(s) = t
                            && let Some(n) = names.get(s.as_str())
                        {
                            *s = n.clone();
                        }
                    }
                }
            }
        }
        let sql = format!(
            "select core.propose({w}, {item}, {}, {}::jsonb, {}, {})",
            lit_str(kind),
            lit_str(&dumps(&change, true, false)),
            lit_opt(opt_str(&d, "why")?),
            lit_opt(opt_str(&d, "source_key")?)
        );
        self.sj(&sql).await
    }

    pub async fn proposal_accept(self: &Arc<Self>, d: D) -> R {
        self.decide(d, "accept").await
    }

    pub async fn proposal_reject(self: &Arc<Self>, d: D) -> R {
        self.decide(d, "reject").await
    }

    pub async fn proposal_later(self: &Arc<Self>, d: D) -> R {
        self.decide(d, "later").await
    }

    /// `{actor, id, version?, change?, note?}`. 받아들이기는 사람이 본 항목 판(version)이 있어야 한다.
    async fn decide(self: &Arc<Self>, d: D, what: &str) -> R {
        let w = self.owner(&d)?;
        let id = need_int(&d, "id")?;
        let version = opt_int(&d, "version")?;
        if version.is_some_and(|v| v > i64::from(i32::MAX)) {
            return Err(bad("version 이 너무 큼"));
        }
        let change = match change_of(&d)? {
            None => "null".to_owned(),
            Some(v) => format!("{}::jsonb", lit_str(&dumps(&v, true, false))),
        };
        let sql = format!(
            "select core.proposal_decide({w}, {id}, {}, {}, {change}, {})",
            lit_str(what),
            version.map_or("null".to_owned(), |v| v.to_string()),
            lit_opt(opt_str(&d, "note")?)
        );
        let out = self.sj(&sql).await?;
        // 받아들여 항목이 바뀌었으면 그 판의 글을 검색에 싣는다(update_item 과 같다)
        if what == "accept"
            && let Some(Value::Int(item)) = dict_of(&out)?.get("item_id")
        {
            let doc = self
                .pg
                .scalar(&format!("select document_id from core.item_events where item_id = {item} order by version desc limit 1"))
                .await?;
            if !doc.is_empty() {
                self.index_later(Some(&int_of(&doc)?));
            }
        }
        Ok(out)
    }

    /// `GET /proposals?limit=&item=`: 지금 볼 열린 제안(나중에로 미룬 것, 끝난 항목의 것은 뺀다)과 그 수.
    pub async fn proposals(&self, q: &Q) -> R {
        let limit = need_limit(q, 20, LIST_TOP, "limit")?;
        let item = match first(q, "item") {
            None | Some("") => "null".to_owned(),
            Some(s) if s.len() <= 18 && s.bytes().all(|b| b.is_ascii_digit()) => s.to_owned(),
            Some(_) => return Err(bad("item 은 숫자")),
        };
        self.sj(&format!("select core.proposal_list({limit}, {item})")).await
    }

    /// `GET /proposal?id=`: 제안 하나(끝난 것도). 항목의 지금 값과 본문 바꾸기의 앞뒤 글이 같이 온다.
    pub async fn proposal(&self, q: &Q) -> R {
        let id = need_id(q)?;
        self.sj(&format!("select core.proposal_get({id})")).await
    }
}
