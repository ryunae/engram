//! 쓰기 경로. 칸을 보는 차례를 바꾸면 먼저 나는 오류가 달라진다.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use engram_core::json::{self, Value, dumps};
use engram_core::pg::{lit_opt, lit_str};
use engram_core::{TRIAGE_TAG, py};

use crate::App;
use crate::args::{crash, jsonb, need_int, need_str, opt_int, opt_str, tag_names, text_array, wants_index};
use crate::fail::{D, Fail, R, bad, reject};
use crate::reads::paged;
use crate::value::{at, dict_of, int_of, into_dict, items_of, list_of};

const TAG_OPS: [&str; 4] = ["rename", "merge", "delete", "add"];
const PREFS: [&str; 6] = ["nav", "day_cards", "tabs", "brief_rules", "star_pins", "star_split_at"];
/// 별자리 지도에 늘 놓는 큰 별 수의 끝(지도 둘레 자리 수).
const STAR_PINS_TOP: usize = 8;
/// 별 나누기를 권하는 기준(아래 별 밖 노트 수)의 끝. DB `core.star_split_at` 과 같다.
const STAR_SPLIT_TOP: i64 = 10_000;
const TAG_NAMES_SECONDS: u64 = 60;
/// 붙여 넣는 이미지의 종류와 한 장의 바이트 수. 마이그레이션 052 의 표 규칙과 같다.
const IMAGE_MIMES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
const IMAGE_BYTES: usize = 2 * 1024 * 1024;
/// 붙이는 일반 파일 한 개의 바이트 수와 이름 길이. 마이그레이션 080 의 표 규칙과 같다.
pub const FILE_BYTES: usize = 10 * 1024 * 1024;
pub const FILE_NAME_CHARS: usize = 200;
/// 서버가 넣는 칸: 이 쓰기가 owner 토큰으로 왔나(`http::serve`). 손님이 보낸 값은 덮인다.
pub const OWNER_TOKEN: &str = "owner_token";
/// 기억의 틀과 종류(마이그레이션 108).
const MEMORY_TYPE: &str = "기억";
const MEMORY_KINDS: [&str; 4] = ["선호", "결정", "사실", "절차"];
/// 틀 「기억」의 체크 칸. 켜진 기억은 시작 안내가 그 프로젝트로 부를 때만 싣는다(`core.brief_memories`).
const ONLY_PROJECT: &str = "프로젝트 전용";
/// 주인 아닌 이름표 하나가 쥘 수 있는 확인 안 된 기억 제안 수. 넘치면 `/remember` 가 409 `too_many_proposals`.
const MEMORY_PROPOSALS: i64 = 50;

fn null_or(n: Option<i64>) -> String {
    n.map_or("null".to_owned(), |v| v.to_string())
}

/// `{**out, k: [paged(it) for it in out[k]]}`.
fn paged_items(mut out: D) -> R<D> {
    let items = list_of(out.get("items").ok_or(Fail::Crash("KeyError"))?)?.to_vec();
    let items = items.into_iter().map(|it| paged(it, 1)).collect::<R<Vec<_>>>()?;
    out.insert("items".into(), Value::List(items));
    Ok(out)
}

impl App {
    /// 접수. 확인필요가 붙은 기억은 같은 문장에서 기억 제안(`core.proposals`)도 남긴다(`core.capture_proposals`).
    pub async fn capture(self: &Arc<Self>, d: D) -> R {
        let actor = self.actor(&d)?.to_owned();
        let via = self.via_prefix(&actor, &d)?;
        if !matches!(d.get("said_by"), Some(Value::Str(s)) if s == "user" || s == "bot") {
            return Err(bad("said_by 는 user 또는 bot"));
        }
        let said_by_bot = matches!(d.get("said_by"), Some(Value::Str(s)) if s == "bot");
        let raw = match d.get("items") {
            Some(Value::List(items)) if !items.is_empty() => items,
            _ => return Err(bad("items 가 없음")),
        };
        let mut items = Vec::with_capacity(raw.len());
        for it in raw {
            let mut it = it.clone();
            if let Value::Dict(m) = &mut it
                && let Some(tags) = m.get("tags")
            {
                let tags = self.checked_tags(tags, &actor).await?;
                m.insert("tags".into(), tags);
            }
            if said_by_bot && self.owner_actor() != Some(actor.as_str()) {
                self.fill_bot_repo(&mut it).await?;
            }
            if !matches!(d.get(OWNER_TOKEN), Some(Value::Bool(true))) {
                unconfirmed(&mut it);
            }
            items.push(it);
        }
        let index = wants_index(&d)?;
        let source_key = need_str(&d, "source_key")?;
        let said_by = need_str(&d, "said_by")?;
        let text = need_str(&d, "text")?;
        let rows = Value::List(items);
        let sql = format!(
            "{}select jsonb_set(c, '{{items}}', (select coalesce(jsonb_agg(core.item((x ->> 'id')::bigint) order by n), '[]') \
             from jsonb_array_elements(c -> 'items') with ordinality x(x, n))) \
             from core.capture_proposals({}, core.capture({}, {}, {}, {}, {}, {}, {}, {})) c",
            via,
            lit_str(&actor),
            lit_str(&self.me),
            self.epoch,
            lit_str(&actor),
            lit_str(source_key),
            lit_str(said_by),
            lit_str(text),
            jsonb(&rows),
            lit_opt(opt_str(&d, "occurred_at")?)
        );
        match self.sj(&sql).await {
            Ok(out) => {
                let out = into_dict(out)?;
                if index {
                    self.index_later(out.get("document_id"));
                }
                Ok(Value::Dict(paged_items(out)?))
            }
            Err(Fail::Reject(reason, _)) if reason == "unknown_area" => {
                let mut names = Vec::new();
                for it in list_of(&rows)? {
                    if let Value::Dict(m) = it {
                        names.extend(items_of(m.get("areas"))?);
                    }
                }
                Err(self.unknown_area(&names).await)
            }
            Err(Fail::Reject(reason, _)) if reason == "unknown_with" => {
                let mut names = Vec::new();
                for it in list_of(&rows)? {
                    if let Value::Dict(m) = it {
                        names.extend(items_of(m.get("with"))?);
                    }
                }
                Err(self.unknown_name(&names, "resolve_who", "unknown_with", "with").await)
            }
            Err(Fail::Reject(reason, _)) if reason == "unknown_project" => {
                let names: Vec<Value> = list_of(&rows)?.iter().filter_map(|it| dict_of(it).ok()?.get("project").cloned()).collect();
                Err(self.unknown_project(&names).await)
            }
            Err(e) => Err(e),
        }
    }

    /// 기억 남기기(계획 3-다). 속은 접수(capture)다. 틀 「기억」, 태그 지식, 다시 볼 날(사실 90일, 선호·결정 180일 뒤)을 채우고,
    /// 확인필요는 접수가 붙인다(owner 토큰이 아니면 출처 칸과 상관없이). 답의 similar 는 비슷한 지식 노트 후보다.
    /// supersedes(옛 기억 번호)를 주면 새 기억에서 그쪽으로 대체 연결을 같이 남긴다. 옛 기억이 가려지는 것은
    /// 새 기억이 확인된 뒤다(`core.memory_hidden`).
    pub async fn remember(self: &Arc<Self>, d: D) -> R {
        let actor = self.actor(&d)?.to_owned();
        let kind = need_str(&d, "kind")?;
        if !MEMORY_KINDS.contains(&kind) {
            return Err(bad("kind 는 선호, 결정, 사실, 절차"));
        }
        let title = need_str(&d, "title")?;
        let body = opt_str(&d, "body")?.unwrap_or_default();
        let mut props = D::new();
        props.insert("종류".into(), Value::str(kind));
        if let Some(source) = opt_str(&d, "source")? {
            props.insert("출처".into(), Value::str(source));
        }
        let days = match kind {
            "사실" => Some(90),
            "선호" | "결정" => Some(180),
            _ => None,
        };
        let review = match (opt_str(&d, "review_on")?, days) {
            (Some(day), _) => Some(day.to_owned()),
            (None, Some(n)) => Some(self.pg.scalar(&format!("select ((now() at time zone core.tz())::date + {n})::text")).await?),
            (None, None) => None,
        };
        // 대체할 옛 기억은 쓰기 전에 본다. 접수 뒤에 연결만 거절되면 연결 없는 제안이 남는다
        let old = opt_int(&d, "supersedes")?;
        if let Some(old) = old
            && self
                .pg
                .scalar(&format!("select count(*) from core.items where id = {old} and kind = 'note' and '지식' = any (tags)"))
                .await?
                != "1"
        {
            return Err(bad("supersedes 는 지식 노트(기억) 번호"));
        }
        if let Some(day) = review {
            props.insert("다시 볼 날".into(), Value::Str(day));
        }
        // 프로젝트 전용: 시작 안내가 그 프로젝트로 부를 때만 싣는다. 프로젝트 없이 켜면 어디에도 안 실리니 거절한다
        if matches!(d.get("only_project"), Some(Value::Bool(true))) {
            if !["project", "project_id"].iter().any(|k| d.get(*k).is_some_and(py::truthy)) {
                return Err(bad("only_project 는 project 와 함께"));
            }
            props.insert(ONLY_PROJECT.into(), Value::Bool(true));
        }
        let mut item = D::new();
        for (k, v) in [("kind", "note"), ("type", MEMORY_TYPE), ("title", title), ("body", body)] {
            item.insert(k.into(), Value::str(v));
        }
        item.insert("tags".into(), Value::List(vec![Value::str("지식")]));
        item.insert("props".into(), Value::Dict(props));
        for k in ["areas", "project", "project_id"] {
            if let Some(v) = d.get(k) {
                item.insert(k.into(), v.clone());
            }
        }
        let owner = matches!(d.get(OWNER_TOKEN), Some(Value::Bool(true)));
        if !owner && self.owner_actor() != Some(actor.as_str()) {
            // 같은 source_key 다시 보내기는 새 제안이 아니라 세지 않는다. 30일 넘은 제안도 세지 않는다
            // (시작 안내에서도 빠진 것이다. 묵은 제안이 자리를 쥐어 새 제안이 영영 막히지 않게)
            let held: i64 = self
                .pg
                .scalar(&format!(
                    "select case when exists (select 1 from core.documents where actor = {a} and source_key = {k}) then 0 else \
                     (select count(*) from core.items i join core.state_at('infinity') s on s.id = i.id \
                       where i.type = '기억' and i.created_by = {a} and '확인필요' = any (s.tags) \
                         and s.status is distinct from 'cancelled' and i.received_at >= now() - interval '30 days') end",
                    a = lit_str(&actor),
                    k = lit_str(opt_str(&d, "source_key")?.unwrap_or_default())
                ))
                .await?
                .parse()
                .map_err(|_| Fail::Crash("ParseIntError: proposals"))?;
            if held >= MEMORY_PROPOSALS {
                let body =
                    [("limit".to_owned(), Value::Int(MEMORY_PROPOSALS.to_string())), ("held".to_owned(), Value::Int(held.to_string()))];
                return Err(Fail::Reject("too_many_proposals".into(), body.into_iter().collect()));
            }
        }
        let mut cap = D::new();
        for k in ["actor", "source_key", "occurred_at", "via", "index", OWNER_TOKEN] {
            if let Some(v) = d.get(k) {
                cap.insert(k.into(), v.clone());
            }
        }
        cap.insert("said_by".into(), Value::str(if owner { "user" } else { "bot" }));
        cap.insert("text".into(), Value::str(if body.is_empty() { title } else { body }));
        cap.insert("items".into(), Value::List(vec![Value::Dict(item)]));
        let Value::Dict(mut out) = self.capture(cap).await? else { return Err(Fail::Crash("TypeError: capture")) };
        let made: Vec<String> = list_of(out.get("items").ok_or(Fail::Crash("KeyError"))?)?
            .iter()
            .filter_map(|it| match dict_of(it).ok()?.get("id") {
                Some(Value::Int(n)) => Some(n.clone()),
                _ => None,
            })
            .collect();
        self.embed_for_like(&made.iter().filter_map(|n| n.parse().ok()).collect::<Vec<i128>>()).await;
        let similar = self
            .sj(&format!(
                "select core.memory_like({}, {}, array[{}]::bigint[])",
                lit_str(&format!("{title} {body}")),
                lit_str(&actor),
                made.join(",")
            ))
            .await?;
        out.insert("similar".into(), similar);
        if let (Some(old), Some(new)) = (old, made.first()) {
            // 같은 연결이 있으면 그 번호를 돌려준다(다시 보내기). 확인된 기억에서 나가는 연결은 주인만 건다(core.memory_confirm)
            let w = self.writer(&d)?;
            self.pg.scalar(&format!("select core.add_link({w}, {new}, {old}, 'supersedes', '{{}}', null)")).await?;
            out.insert("supersedes".into(), Value::int(old.into()));
        }
        Ok(Value::Dict(out))
    }

    /// DB 는 이유 코드만 낸다. 찾지 못한 이름의 후보를 다시 찾아 본문에 붙인다.
    pub async fn unknown_project(&self, names: &[Value]) -> Fail {
        self.unknown_name(names, "resolve_project", "unknown_project", "project").await
    }

    async fn unknown_area(&self, names: &[Value]) -> Fail {
        self.unknown_name(names, "resolve_area", "unknown_area", "area").await
    }

    async fn unknown_name(&self, names: &[Value], resolver: &str, reason: &str, key: &str) -> Fail {
        for n in names {
            let Value::Str(n) = n else { continue };
            if n.is_empty() {
                continue;
            }
            let r = match self.sj(&format!("select core.{resolver}({})", lit_str(n))).await {
                Ok(r) => r,
                Err(e) => return e,
            };
            if let Ok(Some(candidates)) = dict_of(&r).map(|m| m.get("candidates")) {
                let body = [(key.to_owned(), Value::str(n)), ("candidates".to_owned(), candidates.clone())];
                return Fail::Reject(reason.to_owned(), body.into_iter().collect());
            }
        }
        Fail::Reject(reason.to_owned(), [("candidates".to_owned(), Value::List(Vec::new()))].into_iter().collect())
    }

    pub async fn update_item(self: &Arc<Self>, d: D) -> R {
        let actor = self.actor(&d)?.to_owned();
        let via = self.via_prefix(&actor, &d)?;
        let item_id = need_int(&d, "id")?;
        let ev = need_int(&d, "expected_version")?;
        let Some(Value::Dict(changes)) = d.get("changes") else { return Err(bad("changes 가 없음")) };
        let mut changes = changes.clone();
        if let Some(tags) = changes.get("tags") {
            let tags = self.checked_tags(tags, &actor).await?;
            changes.insert("tags".into(), tags);
        }
        let (key, text) = (opt_str(&d, "source_key")?, opt_str(&d, "text")?);
        if key.is_none() != text.is_none() || key == Some("") || text == Some("") {
            return Err(bad("source_key 와 text 는 함께"));
        }
        // 원문을 누가 한 말로 남길지. 없으면 user 다. 봇이 스스로 한 손질은 bot 으로 보내야 「시킨 수」에 안 섞인다.
        let said_by = match d.get("said_by") {
            None => "user",
            Some(Value::Str(s)) if s == "user" || s == "bot" => s.as_str(),
            Some(_) => return Err(bad("said_by 는 user 또는 bot")),
        };
        let index = wants_index(&d)?;
        // 한 쪽(8000자)보다 긴 본문을 더 짧은 본문으로 덮는 저장은, 모든 쪽을 읽었다고 밝힌 것(whole_body)만 받는다.
        // 첫 쪽만 읽고 고쳐 저장하면 뒤를 잃는다. 화면은 늘 전체 본문을 고치므로 whole_body 를 붙여 보낸다.
        let whole = match d.get("whole_body") {
            None | Some(Value::Bool(false)) => false,
            Some(Value::Bool(true)) => true,
            Some(_) => return Err(bad("whole_body 는 true 또는 false")),
        };
        if !whole && let Some(Value::Str(new)) = changes.get("body") {
            let was = self.pg.scalar(&format!("select coalesce(char_length(core.item({item_id}) ->> 'body'), 0)")).await?;
            let was: usize = was.trim().parse().unwrap_or(0);
            if was > crate::limits::ITEM_PAGE_CHARS && new.chars().count() < was {
                return Err(reject("long_body_cut"));
            }
        }
        // 옛 판으로 되돌리기: 본문을 그 판의 것으로 바꾼다. 옛 본문은 DB 안에서 읽어 넣는다(긴 글을 주고받지 않는다).
        // 그 판까지 남은 본문이 없으면 body 가 null 이 되어 invalid_change 로 거절된다.
        let back = match opt_int(&d, "body_from_version")? {
            None => String::new(),
            Some(_) if changes.contains_key("body") => return Err(bad("body 와 body_from_version 은 함께 못 씀")),
            Some(n) if !(1..=999_999_999).contains(&n) => return Err(bad("body_from_version 은 1 이상의 숫자")),
            Some(n) => format!(" || jsonb_build_object('body', core.item_version({item_id}, {n}) ->> 'body')"),
        };
        // 고정(pin): 태그 「고정」을 붙이거나 뗀다. 지금 태그는 DB 안에서 읽어, 다른 태그를 건드리지 않는다.
        let pin = match d.get("pin") {
            None | Some(Value::Null) => String::new(),
            Some(_) if changes.contains_key("tags") => return Err(bad("tags 와 pin 은 함께 못 씀")),
            Some(Value::Bool(on)) => format!(
                " || jsonb_build_object('tags', (select coalesce(jsonb_agg(t), '[]') from jsonb_array_elements_text(core.item({item_id}) -> 'tags') t \
                 where t <> '고정'){})",
                if *on { " || '[\"고정\"]'" } else { "" }
            ),
            Some(_) => return Err(bad("pin 은 true 또는 false")),
        };
        let changes = Value::Dict(changes);
        let sql = format!(
            "{}select core.update_item({}, {}, {}, {item_id}, {ev}, {}::jsonb{back}{pin}, {}, {}, {}, {})",
            via,
            lit_str(&self.me),
            self.epoch,
            lit_str(&actor),
            lit_str(&dumps(&changes, true, false)),
            lit_opt(opt_str(&d, "occurred_at")?),
            lit_opt(key),
            lit_opt(text),
            lit_str(said_by)
        );
        match self.update_and_index(&sql, item_id, index).await {
            Err(Fail::Reject(reason, _)) if reason == "unknown_project" => {
                let names: Vec<Value> = dict_of(&changes)?.get("project").cloned().into_iter().collect();
                Err(self.unknown_project(&names).await)
            }
            Err(Fail::Reject(reason, _)) if reason == "version_conflict" => {
                let now = self.pg.scalar(&format!("select core.item({item_id})")).await?;
                if now.is_empty() {
                    return Err(reject("not_found"));
                }
                let item = paged(json::loads(&now).map_err(crash("JSONDecodeError"))?, 1)?;
                Err(Fail::Reject(reason, [("item".to_owned(), item)].into_iter().collect()))
            }
            done => done,
        }
    }

    async fn update_and_index(self: &Arc<Self>, sql: &str, item_id: i64, index: bool) -> R {
        let out = into_dict(self.sj(sql).await?)?;
        let quiet = |k: &str| out.get(k).is_some_and(py::truthy);
        if index && !quiet("noop") && !quiet("replayed") {
            let doc = self
                .pg
                .scalar(&format!("select document_id from core.item_events where item_id = {item_id} order by version desc limit 1"))
                .await?;
            if !doc.is_empty() {
                self.index_later(Some(&int_of(&doc)?));
            }
        }
        // 반복 할 일을 끝내 생긴 다음 회차(core.repeat_next)도 검색에 싣는다
        if let Some(Value::Dict(next)) = out.get("next") {
            self.index_later(next.get("document_id"));
        }
        let mut out = out;
        let item = out.get("item").cloned().ok_or(Fail::Crash("KeyError"))?;
        out.insert("item".into(), paged(item, 1)?);
        Ok(Value::Dict(out))
    }

    pub async fn create_project(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let opt = |k: &str| match d.get(k) {
            None | Some(Value::Null) => "null".to_owned(),
            Some(v) => jsonb(v),
        };
        let name = lit_str(need_str(&d, "name")?);
        let subkind = lit_str(need_str(&d, "subkind")?);
        let (typ, status, due, summary) = (
            lit_opt(opt_str(&d, "type")?),
            lit_opt(opt_str(&d, "status")?),
            lit_opt(opt_str(&d, "due")?),
            lit_opt(opt_str(&d, "summary")?),
        );
        let aliases = opt("aliases");
        let parent = null_or(opt_int(&d, "parent")?);
        let (props, raw) = (opt("props"), opt("raw_frontmatter"));
        let source_path = lit_opt(opt_str(&d, "source_path")?);
        let archive = opt("archive");
        let key = lit_str(need_str(&d, "source_key")?);
        let occurred = lit_opt(opt_str(&d, "occurred_at")?);
        let made = self.sj(&format!("select core.create_project({w}, {name}, {subkind}, {typ}, {status}, {due}, {summary}, {aliases}, {parent}, {props}, {raw}, {source_path}, {archive}, {key}, {occurred})")).await;
        // 이름표는 프로젝트·영역·서랍·사람이 하나를 같이 쓴다. 겹쳐서 못 만들었으면 그 이름을 이미 쓰는 행을 후보로 붙인다
        if !matches!(&made, Err(Fail::Reject(reason, _)) if reason == "alias_taken") {
            return made;
        }
        let mut names = vec![d.get("name").cloned().unwrap_or(Value::Null)];
        if let Some(Value::List(more)) = d.get("aliases") {
            names.extend(more.iter().cloned());
        }
        names.retain(|n| matches!(n, Value::Str(_)));
        let held = self.sj(&format!("select core.name_holders({})", jsonb(&Value::List(names)))).await?;
        let body = [("name".to_owned(), d.get("name").cloned().unwrap_or(Value::Null)), ("candidates".to_owned(), held)];
        Err(Fail::Reject("alias_taken".to_owned(), body.into_iter().collect()))
    }

    pub async fn pref_set(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let (name, value) = (d.get("name"), d.get("value"));
        let wrong = || {
            bad(
                "name 은 nav, day_cards, tabs 가운데 하나에 value 는 글자 목록, brief_rules 에 value 는 노트 번호, star_pins 에 value 는 영역 번호 목록(8개까지), star_split_at 에 value 는 1~10000",
            )
        };
        let Some(Value::Str(name)) = name.filter(|n| matches!(n, Value::Str(s) if PREFS.contains(&s.as_str()))) else {
            return Err(wrong());
        };
        // brief_rules: /brief 의 규칙 칸이 읽을 노트 번호(core.brief). 노트가 있는지는 읽을 때 본다(지워지면 규칙 칸이 빈다)
        let fits = |v: &&Value| match (name.as_str(), v) {
            ("brief_rules", Value::Int(n)) => n.parse::<i64>().is_ok_and(|n| n > 0),
            ("brief_rules", _) => false,
            // star_pins: 별자리 지도에 늘 놓는 큰 별(영역 번호, 차례대로). 살아 있는 맨 위 영역인지는 읽을 때 본다(core.star_map)
            ("star_pins", Value::List(items)) => {
                items.len() <= STAR_PINS_TOP && items.iter().all(|x| matches!(x, Value::Int(n) if n.parse::<i64>().is_ok_and(|n| n > 0)))
            }
            ("star_pins", _) => false,
            // star_split_at: 별 나누기를 권하는 기준(사용자 결정 12/26, 기본 100). 이 수를 넘으면 별 판이 나누기를 권한다
            ("star_split_at", Value::Int(n)) => n.parse::<i64>().is_ok_and(|n| (1..=STAR_SPLIT_TOP).contains(&n)),
            ("star_split_at", _) => false,
            (_, Value::List(items)) => items.iter().all(|x| matches!(x, Value::Str(_))),
            _ => false,
        };
        let Some(value) = value.filter(fits) else {
            return Err(wrong());
        };
        self.pg.scalar(&format!("select core.pref_set({w}, {}, {}::jsonb)", lit_str(name), lit_str(&dumps(value, false, false)))).await?;
        Ok(Value::dict([("ok", Value::Bool(true))]))
    }

    /// 최근 연 항목에 하나 올린다(`core.recent_push`). 화면이 항목을 열 때 부른다. 설정(`/prefs`)처럼 주인만 쓴다.
    pub async fn recent_push(&self, d: D) -> R {
        let w = self.owner(&d)?;
        self.pg.scalar(&format!("select core.recent_push({w}, {})", need_int(&d, "id")?)).await?;
        Ok(Value::dict([("ok", Value::Bool(true))]))
    }

    /// 틀의 기본 보기(`core.set_type_view`). 틀 항목 표가 주소에 `view` 가 없을 때 여는 보기다. 틀 정의와 판 번호는 그대로다.
    pub async fn type_view(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let name = need_str(&d, "name")?;
        let (view, by) = (opt_str(&d, "view")?.unwrap_or(""), opt_str(&d, "by")?.unwrap_or(""));
        self.pg.scalar(&format!("select core.set_type_view({w}, {}, {}, {})", lit_str(name), lit_str(view), lit_str(by))).await?;
        Ok(Value::dict([("ok", Value::Bool(true))]))
    }

    /// 틀의 본문 틀(`core.set_type_body`). 그 틀로 본문 없이 만든 항목에 채워진다. 빈 글이면 본문 틀을 뗀다. 틀 정의와 판 번호는 그대로다.
    pub async fn type_body(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let name = need_str(&d, "name")?;
        let Some(Value::Str(body)) = d.get("body") else { return Err(bad("body 는 글")) };
        self.pg.scalar(&format!("select core.set_type_body({w}, {}, {})", lit_str(name), lit_str(body))).await?;
        Ok(Value::dict([("ok", Value::Bool(true))]))
    }

    /// 붙여 넣은 이미지 한 장을 넣고 번호를 돌려준다. 같은 바이트가 이미 있으면 그 번호다.
    /// 바이트는 소문자 16진 글자 `hex` 로 받는다. 그 글자들로는 비밀값 규칙(`guard::secret_rule`)의 어느 모양도 만들어지지 않아,
    /// 그림 바이트가 우연히 규칙에 걸려 거절되는 일이 없다(base64 는 걸릴 수 있다). 그림 안에 찍힌 글자는 보지 못한다.
    pub async fn image_add(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let mime = need_str(&d, "mime")?;
        if !IMAGE_MIMES.contains(&mime) {
            return Err(bad("mime 은 image/png, image/jpeg, image/gif, image/webp"));
        }
        let hex = need_str(&d, "hex")?;
        if hex.len() % 2 == 1 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(bad("hex 는 소문자 16진 글자"));
        }
        if hex.len() > 2 * IMAGE_BYTES {
            return Err(bad("이미지가 2MB 를 넘음"));
        }
        self.sj(&format!("select core.image_add({w}, {}, {})", lit_str(mime), lit_str(hex))).await
    }

    /// 글에 붙이는 일반 파일 하나를 넣고 `{id, bytes, name}` 을 돌려준다. 같은 바이트·같은 이름이 있으면 그 번호다.
    /// 바이트는 그림처럼 소문자 16진 글자 `hex` 로 받는다. `mime` 이 모양에 맞지 않으면 DB 가 `application/octet-stream` 으로 둔다.
    pub async fn file_add(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let name = py::strip(need_str(&d, "name")?);
        if name.is_empty() || name.chars().count() > FILE_NAME_CHARS || name.chars().any(|c| c.is_control() || c == '/' || c == '\\') {
            return Err(bad("name 은 1~200자, 제어 글자와 / \\ 없이"));
        }
        let mime = opt_str(&d, "mime")?.unwrap_or("");
        let hex = need_str(&d, "hex")?;
        if hex.is_empty() || hex.len() % 2 == 1 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(bad("hex 는 소문자 16진 글자"));
        }
        if hex.len() > 2 * FILE_BYTES {
            return Err(bad("파일이 10MB 를 넘음"));
        }
        self.sj(&format!("select core.file_add({w}, {}, {}, {})", lit_str(name), lit_str(mime), lit_str(hex))).await
    }

    fn forget_tag_names(&self) {
        self.tag_renames.lock().expect("잠근 채 끝나지 않는다").0 = None;
    }

    /// 변경·병합·삭제·추가. apply 가 JSON true 일 때만 쓰고 그 밖에는 미리 보기다. 소유자만 한다.
    pub async fn tag_op(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let op = match d.get("op") {
            Some(Value::Str(op)) if TAG_OPS.contains(&op.as_str()) => op,
            _ => return Err(bad("op 는 rename, merge, delete, add")),
        };
        let tags = tag_names(&d, "tags")?;
        let scope = tag_names(&d, "scope")?;
        let target = py::strip(opt_str(&d, "target")?.unwrap_or(""));
        let target = Some(target).filter(|t| !t.is_empty());
        let term = opt_str(&d, "q")?;
        // 고른 태그 하나로 합칠 때 그 태그는 그대로 둔다
        let kept: Vec<String> = tags.iter().filter(|t| Some(t.as_str()) != target).cloned().collect();
        let tags = if kept.is_empty() { tags } else { kept };
        let args = format!("{}, {}, {}, {}, {}", lit_str(op), text_array(&tags), lit_opt(target), text_array(&scope), lit_opt(term));
        if !crate::args::is_true(&d, "apply") {
            return self.sj(&format!("select core.tag_preview({args})")).await;
        }
        let out = self.sj(&format!("select core.tag_apply({w}, {args})")).await?;
        self.forget_tag_names();
        Ok(out)
    }

    pub async fn tag_undo(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let out = self.sj(&format!("select core.tag_undo({w}, {})", need_int(&d, "op_id")?)).await?;
        self.forget_tag_names();
        Ok(out)
    }

    pub(crate) async fn renamed_tags(&self) -> R<Arc<HashMap<String, String>>> {
        let now = Instant::now();
        {
            let held = self.tag_renames.lock().expect("잠근 채 끝나지 않는다");
            if held.0.is_some_and(|at| now - at <= Duration::from_secs(TAG_NAMES_SECONDS)) {
                return Ok(held.1.clone());
            }
        }
        let rows = self.pg.json("select alias, tag from core.tag_aliases").await?;
        let mut names = HashMap::new();
        for r in list_of(&rows)? {
            if let (Value::Str(alias), Value::Str(tag)) = (at(r, "alias")?, at(r, "tag")?) {
                names.insert(alias.clone(), tag.clone());
            }
        }
        let names = Arc::new(names);
        *self.tag_renames.lock().expect("잠근 채 끝나지 않는다") = (Some(now), names.clone());
        Ok(names)
    }

    /// 쓰기가 보낸 태그. 합친 옛 이름은 새 이름으로 바꾸고, 켜져 있으면 봇이 처음 쓰는 태그에 확인필요를 붙인다.
    pub async fn checked_tags(&self, tags: &Value, actor: &str) -> R {
        let Value::List(items) = tags else { return Ok(tags.clone()) };
        if !items.iter().all(|t| matches!(t, Value::Str(_))) {
            return Ok(tags.clone());
        }
        let names = self.renamed_tags().await?;
        let mut out: Vec<String> = Vec::new();
        for t in items {
            let Value::Str(t) = t else { continue };
            let t = names.get(t).unwrap_or(t);
            if !out.contains(t) {
                out.push(t.clone());
            }
        }
        let review = self.raw.get("bot_new_tags").and_then(toml::Value::as_str) == Some("review");
        if review && Some(actor) != self.owner_actor() && !out.is_empty() && !out.iter().any(|t| t == TRIAGE_TAG) {
            let unknown = self
                .pg
                .scalar(&format!(
                    "select exists (select 1 from unnest({}) t where not exists (select 1 from core.items i where i.tags @> array[t]))",
                    text_array(&out)
                ))
                .await?;
            if unknown == "t" {
                out.push(TRIAGE_TAG.to_owned());
            }
        }
        Ok(crate::value::strings(out))
    }

    pub async fn add_alias(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let item_id = need_int(&d, "id")?;
        let alias = need_str(&d, "alias")?;
        self.pg.scalar(&format!("select core.add_alias({w}, {item_id}, {})", lit_str(alias))).await?;
        Ok(Value::dict([("id", Value::int(item_id.into())), ("alias", Value::str(alias))]))
    }

    pub async fn remove_alias(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let item_id = need_int(&d, "id")?;
        let alias = need_str(&d, "alias")?;
        self.pg.scalar(&format!("select core.remove_alias({w}, {item_id}, {})", lit_str(alias))).await?;
        Ok(Value::dict([("id", Value::int(item_id.into())), ("alias", Value::str(alias))]))
    }

    pub async fn add_link(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let from = need_int(&d, "from")?;
        let to = need_int(&d, "to")?;
        let kind = lit_str(need_str(&d, "kind")?);
        let props = jsonb(d.get("props").unwrap_or(&Value::Dict(D::new())));
        let occurred = lit_opt(opt_str(&d, "occurred_at")?);
        let id = self.pg.scalar(&format!("select core.add_link({w}, {from}, {to}, {kind}, {props}, {occurred})")).await?;
        Ok(Value::dict([("id", int_of(&id)?)]))
    }

    pub async fn remove_link(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let link_id = need_int(&d, "id")?;
        self.pg.scalar(&format!("select core.remove_link({w}, {link_id}, {})", lit_opt(opt_str(&d, "occurred_at")?))).await?;
        Ok(Value::dict([("id", Value::int(link_id.into()))]))
    }

    pub async fn set_spots(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let Some(spots @ Value::Dict(_)) = d.get("spots") else { return Err(bad("spots 가 객체가 아님")) };
        self.pg.scalar(&format!("select core.set_board_spots({w}, {}, {})", need_int(&d, "id")?, jsonb(spots))).await?;
        Ok(Value::Dict(D::new()))
    }

    /// 판 자리의 열쇠 몇 개만 바꾸거나 지운다. 나머지 열쇠는 그대로다.
    pub async fn patch_spots(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let Some(set @ Value::Dict(_)) = d.get("set") else { return Err(bad("set 이 객체가 아님")) };
        let Some(drop @ Value::List(keys)) = d.get("drop") else { return Err(bad("drop 이 목록이 아님")) };
        if !keys.iter().all(|k| matches!(k, Value::Str(_))) {
            return Err(bad("drop 에 글자가 아닌 것이 있음"));
        }
        let sql = format!("select core.patch_board_spots({w}, {}, {}, {})", need_int(&d, "id")?, jsonb(set), jsonb(drop));
        self.pg.scalar(&sql).await?;
        Ok(Value::Dict(D::new()))
    }

    pub async fn set_parent(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let id = need_int(&d, "id")?;
        // 빈 부모(null)는 떼기만 한다. 답의 link 도 null 이다
        let parent = null_or(opt_int(&d, "parent")?);
        let link = self.pg.scalar(&format!("select core.move_under({w}, {id}, {parent})")).await?;
        Ok(Value::dict([("link", if link.is_empty() { Value::Null } else { int_of(&link)? })]))
    }
}

/// 틀 「기억」 항목에 확인필요를 붙인다. owner 토큰이 아닌 접수는 봇이 출처를 무엇이라 적든 제안이다.
/// 태그 칸이 목록이 아니면 그대로 둔다(DB 가 거절한다).
fn unconfirmed(it: &mut Value) {
    let Value::Dict(m) = it else { return };
    if !matches!(m.get("type"), Some(Value::Str(t)) if t == MEMORY_TYPE) {
        return;
    }
    let mut tags = match m.get("tags") {
        None => Vec::new(),
        Some(Value::List(t)) => t.clone(),
        Some(_) => return,
    };
    if !tags.iter().any(|t| matches!(t, Value::Str(s) if s == TRIAGE_TAG)) {
        tags.push(Value::str(TRIAGE_TAG));
    }
    m.insert("tags".into(), Value::List(tags));
}

/// 접수 보정. 작업판 모듈을 빌드에서 빼도 접수는 같아야 해서 코어 쪽에 둔다(작업판 표가 아니라 core.items 만 읽는다).
impl App {
    /// 봇이 접수(capture)로 만든 개발 일에 repo 를 채운다. repo 칸이 없으면 개인 할 일 화면(040 의 work_task)에 섞이기 때문이다.
    /// 값은 그 프로젝트에서 repo 를 단 가장 최근 작업판 일에서 가져온다. 프로젝트가 없거나 개발 일이 없던 프로젝트면 건드리지 않는다.
    pub async fn fill_bot_repo(&self, it: &mut Value) -> Result<(), Fail> {
        let Value::Dict(m) = it else { return Ok(()) };
        if !matches!(m.get("kind"), Some(Value::Str(k)) if k == "task") {
            return Ok(());
        }
        if matches!(m.get("props"), Some(Value::Dict(p)) if p.contains_key("repo")) {
            return Ok(());
        }
        let project = match (m.get("project_id"), m.get("project")) {
            (Some(Value::Int(n)), _) => n.clone(),
            (_, Some(Value::Str(name))) if !name.is_empty() => {
                let out = self.sj(&format!("select core.resolve_project({})", lit_str(name))).await?;
                match dict_of(&out)?.get("id") {
                    Some(Value::Int(n)) => n.clone(),
                    _ => return Ok(()),
                }
            }
            _ => return Ok(()),
        };
        if !project.bytes().all(|b| b.is_ascii_digit()) || project.is_empty() {
            return Ok(());
        }
        let repo = self
            .pg
            .scalar(&format!(
                "select props ->> 'repo' from core.items where kind = 'task' and project_id = {project} \
                 and coalesce(props ->> 'repo', '') <> '' order by id desc limit 1"
            ))
            .await?;
        if repo.is_empty() {
            return Ok(());
        }
        match m.get_mut("props") {
            Some(Value::Dict(p)) => {
                p.insert("repo".into(), Value::Str(repo));
            }
            None => {
                m.insert("props".into(), Value::dict([("repo", Value::Str(repo))]));
            }
            _ => {}
        }
        Ok(())
    }
}
