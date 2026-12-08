//! 원고(`/ms`). 일은 스키마 `manuscript` 의 함수가 하고, 여기서는 칸 검사와 조각 나누기(줄 단위 비교)만 한다.
//! 본문을 바꾸는 길은 제안 수락과 스냅샷 되돌리기 둘이고, 둘 다 DB 가 스냅샷을 먼저 남긴다.

use std::sync::Arc;

use engram_core::json::{self, Value};
use engram_core::pg::{PgFail, lit_bool, lit_opt, lit_str};
use engram_core::py;

use crate::App;
use crate::args::{
    crash, first, is_true, jsonb, need_id, need_int, need_limit, need_part, need_reason, need_str, no_names, opt_int, opt_str, wants_index,
};
use crate::diff::{Piece, marks_json, pieces, pieces_json};
use crate::fail::{D, Fail, Q, R, bad, reject};
use crate::reads::paged;
use crate::value::{at, i128_of, into_dict, list_of, text};

const STATUSES: [&str; 3] = ["open", "accepted", "rejected"];
const FINDING_STATUSES: [&str; 3] = ["open", "fixed", "skipped"];
const JOBS: [&str; 4] = ["draft", "polish", "check", "digest"];
/// 맥락의 past 구역에 싣는 글 수와 글 하나의 길이(글자).
const PAST_ITEMS: usize = 5;
const PAST_CHARS: usize = 600;
/// 본문 찾기(`/ms/find`)가 글 하나에 싣는 낱말 둘레 글의 길이(글자).
const FIND_CHARS: usize = 300;
/// 한 번에 옮기는 글 수(`/ms/move` 의 `ids`). DB(`manuscript.move_many`)도 같은 수에서 거절한다.
const MOVE_IDS: usize = 200;
/// 한 번에 바꾸거나 되돌리는 글 수(`/ms/replace` 의 `rows`). DB(`manuscript.replace_exact`)도 같은 수에서 거절한다.
const REPLACE_ROWS: usize = 500;

/// 앞 글에 고른 조각(0부터)만 넣은 글.
fn merged(before: &str, all: &[Piece], pick: &[usize]) -> String {
    let a: Vec<&str> = before.split('\n').collect();
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0;
    for (k, p) in all.iter().enumerate() {
        out.extend(&a[i..p.at]);
        if pick.contains(&k) {
            out.extend(&p.add);
        } else {
            out.extend(&a[p.at..p.at + p.del]);
        }
        i = p.at + p.del;
    }
    out.extend(&a[i..]);
    out.join("\n")
}

fn lit_int(n: Option<i64>) -> String {
    n.map_or("null".to_owned(), |v| v.to_string())
}

/// 항목 id 목록을 `array[1, 2]::bigint[]` 로. 숫자가 아닌 것이 섞였으면 None.
fn id_array(ids: &[Value]) -> Option<String> {
    ids.iter()
        .all(|v| matches!(v, Value::Int(n) if n.len() <= 18 && n.bytes().all(|b| b.is_ascii_digit())))
        .then(|| format!("array[{}]::bigint[]", ids.iter().map(py::str_of).collect::<Vec<_>>().join(", ")))
}

/// 물음의 숫자 칸. 없으면 None.
fn opt_q_id(q: &Q, k: &str) -> R<Option<i64>> {
    match first(q, k) {
        None => Ok(None),
        Some(s) if !s.is_empty() && s.len() <= 18 && s.bytes().all(|b| b.is_ascii_digit()) => {
            s.parse().map(Some).map_err(crash("ValueError"))
        }
        Some(_) => Err(bad(format!("{k} 는 숫자"))),
    }
}

/// `[[양의 정수, 양의 정수], ...]` 를 jsonb 글로. 1개부터 `REPLACE_ROWS` 개까지다.
fn pairs(d: &D, k: &str) -> R<String> {
    let whole = |v: &Value| matches!(v, Value::Int(n) if (1..=18).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()) && !n.starts_with('0'));
    match d.get(k) {
        Some(Value::List(rows))
            if (1..=REPLACE_ROWS).contains(&rows.len())
                && rows.iter().all(|r| matches!(r, Value::List(p) if p.len() == 2 && p.iter().all(whole))) =>
        {
            Ok(jsonb(&Value::List(rows.clone())))
        }
        _ => Err(bad(format!("{k} 는 [id, 버전] 쌍 1개부터 {REPLACE_ROWS}개까지의 목록"))),
    }
}

/// 답의 `item` 본문을 첫 쪽으로 자른다(PUT /item 과 같다).
fn first_page(out: Value) -> R {
    let mut out = into_dict(out)?;
    if let Some(item) = out.get("item").cloned() {
        out.insert("item".into(), paged(item, 1)?);
    }
    Ok(Value::Dict(out))
}

impl App {
    /// 줄이 없으면(`null`) not_found.
    async fn ms_found(&self, sql: &str) -> R {
        match self.sj(&format!("select set_config('TimeZone', core.tz(), false);\nselect coalesce(({sql}), 'null')")).await? {
            Value::Null => Err(reject("not_found")),
            v => Ok(v),
        }
    }

    /// 버전 충돌의 답. PUT /item 처럼 지금 항목을 붙인 409 다.
    async fn ms_conflict(&self, item_sql: &str) -> Fail {
        let now = match self.pg.scalar(&format!("select core.item(({item_sql}))")).await {
            Ok(now) if now.is_empty() => return reject("not_found"),
            Ok(now) => now,
            Err(e) => return e.into(),
        };
        match json::loads(&now).map_err(crash("JSONDecodeError")).and_then(|item| paged(item, 1)) {
            Ok(item) => Fail::Reject("version_conflict".to_owned(), [("item".to_owned(), item)].into_iter().collect()),
            Err(e) => e,
        }
    }

    /// 버전을 보는 쓰기. 버전이 다르면 지금 항목을 붙여 409 로 돌려준다.
    async fn ms_write(&self, sql: &str, item_sql: &str) -> R {
        match self.sj(sql).await {
            Err(Fail::Reject(reason, _)) if reason == "version_conflict" => Err(self.ms_conflict(item_sql).await),
            Ok(out) => first_page(out),
            Err(e) => Err(e),
        }
    }

    pub async fn ms_children(&self, q: &Q) -> R {
        self.sj(&format!("select manuscript.children({})", need_id(q)?)).await
    }

    pub async fn ms_words(&self, q: &Q) -> R {
        self.ms_found(&format!("select manuscript.count({})", need_id(q)?)).await
    }

    /// 원고 아래 전부를 바인더 순서로 한 번에. 본문은 없다. 원고(틀 「원고」의 프로젝트)가 아니면 400 not_manuscript.
    pub async fn ms_tree(&self, q: &Q) -> R {
        self.sj(&format!("select manuscript.outline({})", need_id(q)?)).await
    }

    /// 원고마다 한 줄: 회차 수, 합계 글자, 진행 상태별 글 수, 마지막에 고친 글.
    pub async fn ms_books(&self, _q: &Q) -> R {
        self.sj("select manuscript.books()").await
    }

    /// 하루 쓴 양. `id` 가 있으면 그 원고 하나(오늘 본문이 바뀐 글마다의 값 `notes` 가 붙는다), 없으면 모든 원고다(`items`).
    /// `days` 는 오늘까지 볼 날 수(1~30, 없으면 30)다. 원고(틀 「원고」의 프로젝트)가 아니면 400 not_manuscript.
    pub async fn ms_daily(&self, q: &Q) -> R {
        let days = need_limit(q, 30, 30, "days")?;
        match first(q, "id") {
            Some(_) => self.sj(&format!("select manuscript.daily({}, {days})", need_id(q)?)).await,
            None => self.sj(&format!("select manuscript.daily_all({days})")).await,
        }
    }

    /// 원고(또는 원고 글 하나)가 쓰는 자료: 원고가 이은 자료집과 그 안 시트, 원고 안에 남은 시트.
    /// `id` 가 글이면 시트마다 그 글에서 건 연결이 `linked` 에 든다. 노트나 프로젝트가 아니면 400 not_manuscript.
    pub async fn ms_library(&self, q: &Q) -> R {
        self.sj(&format!("select manuscript.library({})", need_id(q)?)).await
    }

    /// 원고 하나의 본문 찾기. 찾는 길은 맥락의 past 구역과 같다(`ms_search`).
    /// 글마다 지금 본문에서 낱말 둘레를 자른 `text` 와 낱말이 나온 횟수 `hits` 를 싣는다. 본문이 빈 글은 싣지 않는다.
    /// 벡터 후보로 들어온 글은 낱말이 본문에 없어 `hits` 가 0 일 수 있다.
    pub async fn ms_find(&self, q: &Q) -> R {
        let id = need_id(q)?;
        let limit = need_limit(q, 50, 200, "limit")? as usize;
        let term = first(q, "q").map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| bad("q 가 비었음"))?;
        let book = self
            .pg
            .json(&format!("select i.kind = 'project' and i.type is not distinct from '원고' as book from core.items i where i.id = {id}"))
            .await?;
        match list_of(&book)?.first().map(|r| at(r, "book")).transpose()? {
            None => return Err(reject("not_found")),
            Some(Value::Bool(true)) => {}
            Some(_) => return Err(reject("not_manuscript")),
        }
        let only = format!("i.project_id = {id} and i.type = manuscript.note_frame()");
        let (ids, search) = self.ms_search(term, &only, false).await?;
        let mut items = Vec::new();
        if !ids.is_empty() {
            // 횟수는 낱말마다 센 것의 합이다. 소문자 NFC 로 맞춰 센다(search.rank_window 와 같다)
            let rows = self
                .pg
                .json(&format!(
                    "select i.id, i.title, \
                            (select coalesce(sum((length(b.t) - length(replace(b.t, w.w, ''))) / length(w.w)), 0) \
                               from (select distinct x as w from regexp_split_to_table(lower(normalize({term}, NFC)), '\\s+') x where x <> '') w) as hits, \
                            left(search.rank_window(i.body, {term}), {FIND_CHARS}) as text \
                       from core.items i, lateral (select lower(normalize(i.body, NFC)) as t) b \
                      where i.id in ({}) and i.body <> ''",
                    ids.iter().map(i128::to_string).collect::<Vec<_>>().join(", "),
                    term = lit_str(term)
                ))
                .await?;
            let rows = list_of(&rows)?;
            for n in ids {
                if items.len() == limit {
                    break;
                }
                if let Some(row) = rows.iter().find(|r| matches!(at(r, "id"), Ok(Value::Int(x)) if *x == n.to_string())) {
                    items.push(row.clone());
                }
            }
        }
        Ok(Value::dict([("search", Value::str(search)), ("items", Value::List(items))]))
    }

    /// 원고 하나의 본문에서 정확히 찾기(`q`, 글자 그대로). 순위 검색과 달리 나무의 글을 다 훑고 자르지 않는다.
    /// `case=1` 이면 대소문자를 가린다. 글마다 횟수와 앞의 세 곳(앞뒤 20자)을 싣는다(`manuscript.find_exact`).
    pub async fn ms_find_exact(&self, q: &Q) -> R {
        let id = need_id(q)?;
        let term = first(q, "q").filter(|t| !t.is_empty()).ok_or_else(|| bad("q 가 비었음"))?;
        let case = match first(q, "case") {
            None | Some("0") => false,
            Some("1") => true,
            Some(_) => return Err(bad("case 는 0 또는 1")),
        };
        self.sj(&format!("select manuscript.find_exact({id}, {}, {case})", lit_str(term))).await
    }

    /// 찾아 바꾸기. `rows` 는 `[[글 id, 읽은 버전], ...]` 이다. 글마다 스냅샷을 먼저 남기고 본문의 `find` 를 모두 `with` 로 바꾼다.
    /// 버전이 달라졌거나 너무 긴 글은 건너뛰고 `skipped` 에 싣는다(`manuscript.replace_exact`).
    pub async fn ms_replace(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let (id, find) = (need_int(&d, "id")?, need_str(&d, "find")?);
        let with = opt_str(&d, "with")?.unwrap_or("");
        let rows = pairs(&d, "rows")?;
        self.sj(&format!(
            "select manuscript.replace_exact({w}, {id}, {}, {}, {}, {rows})",
            lit_str(find),
            lit_str(with),
            lit_bool(is_true(&d, "case"))
        ))
        .await
    }

    /// 방금 바꾼 것 되돌리기. `rows` 는 `/ms/replace` 의 `done` 에서 온 `[[스냅샷 id, 바꾼 뒤 버전], ...]` 이다.
    /// 그 사이 다시 고친 글은 되돌리지 않고 `skipped` 에 싣는다(`manuscript.replace_undo`).
    pub async fn ms_replace_undo(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let id = need_int(&d, "id")?;
        let rows = pairs(&d, "rows")?;
        self.sj(&format!("select manuscript.replace_undo({w}, {id}, {rows})")).await
    }

    /// 원고 한정 찾기. `/find` 와 같은 길(낱말 후보 + 벡터 후보 → 리랭커)을 돌리고 `only`(`core.items i` 에 거는 조건)에 맞는 글만 남긴다.
    /// 돌려주는 것은 좋은 순서의 글 id(겹침 없이)와 `search` 값이다. 모델 서버가 없거나 멈췄으면 낱말 후보만 쓰고 `keyword_only` 다.
    /// 찾을 말이 물음표뿐이면(`empty_query`) `empty_ok` 일 때 낱말 후보 없이 가고, 아니면 그대로 거절한다.
    // ponytail: search.find_items 가 전체에서 200건을 먼저 뽑고 여기서 거른다. 다른 노트에 같은 낱말이 많으면 원고의 글을 놓친다.
    // 그게 보이면 find_items 에 한정 조건 인자를 더한다(마이그레이션)
    async fn ms_search(&self, term: &str, only: &str, empty_ok: bool) -> R<(Vec<i128>, &'static str)> {
        let found = self
            .pg
            .json(&format!(
                "select f.item_id, f.document_id, f.title, f.document_text, f.score from search.find_items({}, 200) f \
                 join core.items i on i.id = f.item_id where {only} order by f.score desc, f.document_id desc, f.item_id",
                lit_str(term)
            ))
            .await;
        let hits = match found {
            Ok(rows) => list_of(&rows)?.to_vec(),
            Err(PgFail::Reject(reason)) if empty_ok && reason == "empty_query" => Vec::new(),
            Err(e) => return Err(e.into()),
        };
        let live = self.models().is_some();
        let (ranked, partial) = self.ranked_in(term, hits, Some(only)).await;
        let mut ids: Vec<i128> = Vec::new();
        for hit in &ranked {
            let n = i128_of(at(hit, "item_id")?)?;
            if !ids.contains(&n) {
                ids.push(n);
            }
        }
        Ok((ids, if live && !partial { "ranked" } else { "keyword_only" }))
    }

    /// 장면 하나와 봇 문맥. 긴 본문은 `get` 처럼 쪽으로 나뉜다.
    pub async fn ms_scene(&self, q: &Q) -> R {
        let (id, part) = (need_id(q)?, need_part(q)?);
        let mut out = into_dict(self.sj(&format!("select manuscript.scene({id})")).await?)?;
        let item = out.get("item").cloned().ok_or(Fail::Crash("KeyError"))?;
        out.insert("item".into(), paged(item, part)?);
        Ok(Value::Dict(out))
    }

    /// 봇 맥락 묶음. 구역과 예산은 DB(`manuscript.context`)가 정하고, 여기서는 past 구역만 찾기로 채운다.
    pub async fn ms_context(&self, q: &Q) -> R {
        let id = need_id(q)?;
        let job = match first(q, "job") {
            None => "draft",
            Some(j) if JOBS.contains(&j) => j,
            Some(_) => return Err(bad("job 은 draft, polish, check, digest")),
        };
        let budget = match opt_q_id(q, "budget")? {
            None => "null".to_owned(),
            Some(n) if (1000..=200_000).contains(&n) => n.to_string(),
            Some(_) => return Err(bad("budget 은 1000부터 200000까지")),
        };
        let ctx = self.sj(&format!("select manuscript.context({id}, {}, {budget})", lit_str(job))).await?;
        self.ms_past(id, ctx).await
    }

    /// past 구역: 이 글의 줄거리(없으면 제목)로 `/find` 와 같은 길(낱말 후보 + 벡터 후보 → 리랭커)을 돌리고,
    /// 같은 원고의 원고 글 중 다른 구역에 없는 글만 남은 예산 안에서 싣는다. 싣는 글은 지금 본문에서 낱말 둘레를 자른 것이다.
    /// 모델 서버가 없거나 멈췄으면 낱말 후보만 쓰고 `search` 가 `keyword_only` 다. 원고(프로젝트)에 들지 않은 글은 찾지 않는다(`none`).
    async fn ms_past(&self, id: i64, ctx: Value) -> R {
        let sections = list_of(at(&ctx, "sections")?)?;
        if !sections.iter().any(|s| matches!(at(s, "key"), Ok(Value::Str(k)) if k == "past")) {
            return Ok(ctx);
        }
        let mut seen = vec![i128::from(id)];
        for s in sections {
            for it in list_of(at(s, "items")?)? {
                seen.push(i128_of(at(it, "id")?)?);
            }
        }
        let mut room = i128_of(at(&ctx, "budget")?)? - i128_of(at(&ctx, "chars")?)?;
        let me = self
            .pg
            .json(&format!(
                "select i.project_id as project, coalesce(nullif(btrim(i.props ->> 'synopsis'), ''), i.title) as query \
                 from core.items i where i.id = {id}"
            ))
            .await?;
        let me = list_of(&me)?.first().ok_or_else(|| reject("not_found"))?;
        let (mut items, mut cut, mut search) = (Vec::new(), false, "none");
        if let Value::Int(project) = at(me, "project")? {
            let term = text(me, "query")?;
            let skip = seen.iter().map(i128::to_string).collect::<Vec<_>>().join(", ");
            let only = format!("i.project_id = {project} and i.type = manuscript.note_frame() and i.id not in ({skip})");
            // 줄거리가 물음표뿐이면 찾을 말이 없다. 낱말 후보 없이 간다
            let (mut ids, how) = self.ms_search(term, &only, true).await?;
            search = how;
            ids.truncate(PAST_ITEMS * 2);
            if !ids.is_empty() {
                let rows = self
                    .pg
                    .json(&format!(
                        "select i.id, i.version, i.title, left(search.rank_window(i.body, {}), {PAST_CHARS}) as text \
                         from core.items i where i.id in ({}) and i.body <> ''",
                        lit_str(term),
                        ids.iter().map(i128::to_string).collect::<Vec<_>>().join(", ")
                    ))
                    .await?;
                let rows = list_of(&rows)?;
                for n in ids {
                    let Some(row) = rows.iter().find(|r| matches!(at(r, "id"), Ok(Value::Int(x)) if *x == n.to_string())) else { continue };
                    if items.len() == PAST_ITEMS {
                        break;
                    }
                    let cost = (text(row, "title")?.chars().count() + text(row, "text")?.chars().count()) as i128;
                    if cost > room {
                        cut = true;
                        continue;
                    }
                    room -= cost;
                    items.push(row.clone());
                }
            }
        }
        let mut out = into_dict(ctx)?;
        let budget = i128_of(out.get("budget").ok_or(Fail::Crash("KeyError"))?)?;
        let before = i128_of(out.get("chars").ok_or(Fail::Crash("KeyError"))?)?;
        // room 은 처음에 budget - chars 였다. 줄어든 만큼이 past 가 쓴 글자다
        let used = budget - before - room;
        out.insert("chars".into(), Value::int(before + used));
        out.insert("search".into(), Value::str(search));
        if let Some(Value::List(sections)) = out.get_mut("sections") {
            for s in sections {
                let Value::Dict(m) = s else { continue };
                if matches!(m.get("key"), Some(Value::Str(k)) if k == "past") {
                    m.insert("chars".into(), Value::int(used));
                    m.insert("cut".into(), Value::Bool(cut));
                    m.insert("items".into(), Value::List(std::mem::take(&mut items)));
                }
            }
        }
        Ok(Value::Dict(out))
    }

    pub async fn ms_snapshots(&self, q: &Q) -> R {
        self.sj(&format!("select manuscript.snapshot_list({})", need_id(q)?)).await
    }

    pub async fn ms_snapshot(&self, q: &Q) -> R {
        let (id, part) = (need_id(q)?, need_part(q)?);
        paged(
            self.ms_found(&format!(
                "select manuscript.snapshot_head(s) || jsonb_build_object('body', s.body) from manuscript.snapshots s where s.id = {id}"
            ))
            .await?,
            part,
        )
    }

    /// 스냅샷과 지금 글(또는 `with` 의 다른 스냅샷)의 다른 줄. `before` 가 이 스냅샷 쪽이다.
    pub async fn ms_compare(&self, q: &Q) -> R {
        let (id, with) = (need_id(q)?, opt_q_id(q, "with")?);
        let other = match with {
            Some(w) => format!("select to_jsonb(w) from manuscript.snapshots w where w.id = {w} and w.item_id = s.item_id"),
            None => "select jsonb_build_object('item_id', i.id, 'title', i.title, 'body', i.body, 'item_version', i.version) \
                     from core.items i where i.id = s.item_id"
                .to_owned(),
        };
        let both = self
            .ms_found(&format!(
                "select jsonb_build_object('from', to_jsonb(s), 'to', ({other})) from manuscript.snapshots s \
                 where s.id = {id} and ({other}) is not null"
            ))
            .await?;
        let (from, to) = (text(at(&both, "from")?, "body")?, text(at(&both, "to")?, "body")?);
        let all = pieces(from, to);
        let (list, marks) = (pieces_json(from, &all), marks_json(from, &all));
        let mut out = into_dict(both.clone())?;
        for side in ["from", "to"] {
            if let Some(Value::Dict(m)) = out.get_mut(side) {
                m.shift_remove("body");
            }
        }
        out.insert("same".into(), Value::Bool(all.is_empty()));
        out.insert("pieces".into(), list);
        out.insert("marks".into(), marks);
        Ok(Value::Dict(out))
    }

    /// 그릇 아래 새 글. 원문(`text`)이 없으면 제목이 원문이다.
    pub async fn ms_add(self: &Arc<Self>, d: D) -> R {
        let actor = self.actor(&d)?.to_owned();
        let via = self.via_prefix(&actor, &d)?;
        let w = self.writer(&d)?;
        if !matches!(d.get("said_by"), Some(Value::Str(s)) if s == "user" || s == "bot") {
            return Err(bad("said_by 는 user 또는 bot"));
        }
        let parent = need_int(&d, "parent")?;
        let title = need_str(&d, "title")?;
        let mut props = match d.get("props") {
            None | Some(Value::Null) => D::new(),
            Some(Value::Dict(p)) => p.clone(),
            Some(_) => return Err(bad("props 는 객체")),
        };
        let role = opt_str(&d, "role")?;
        if role.is_some() || !props.contains_key("role") {
            props.insert("role".into(), Value::str(role.unwrap_or("scene")));
        }
        if let Some(s) = opt_str(&d, "synopsis")? {
            props.insert("synopsis".into(), Value::str(s));
        }
        let mut item = D::new();
        item.insert("title".into(), Value::str(title));
        if let Some(body) = opt_str(&d, "body")? {
            item.insert("body".into(), Value::str(body));
        }
        if let Some(tags) = d.get("tags") {
            item.insert("tags".into(), self.checked_tags(tags, &actor).await?);
        }
        item.insert("props".into(), Value::Dict(props));
        let index = wants_index(&d)?;
        let sql = format!(
            "{}{via}select manuscript.add({w}, {parent}, {}, {}, {}, {}, {})",
            no_names(&d),
            jsonb(&Value::Dict(item)),
            lit_str(need_str(&d, "source_key")?),
            lit_str(need_str(&d, "said_by")?),
            lit_str(opt_str(&d, "text")?.filter(|t| !t.is_empty()).unwrap_or(title)),
            lit_int(opt_int(&d, "before")?)
        );
        let out = self.sj(&sql).await?;
        if index && !py::truthy(at(&out, "replayed")?) {
            self.index_later(Some(at(&out, "document_id")?));
        }
        first_page(out)
    }

    /// 글 하나(`id`)나 여러 글(`ids`)을 옮긴다. 둘 중 하나만 받는다.
    /// 여러 글은 바인더 순서대로 `before` 앞(없으면 맨 뒤)에 들어가고, 하나라도 거절되면 아무것도 옮기지 않는다. 답은 `{"moved": [id, …]}` 다.
    pub async fn ms_move(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let many = match d.get("ids") {
            None | Some(Value::Null) => None,
            Some(_) if !matches!(d.get("id"), None | Some(Value::Null)) => return Err(bad("id 와 ids 는 둘 중 하나만")),
            Some(Value::List(ids)) if (1..=MOVE_IDS).contains(&ids.len()) => Some(id_array(ids).ok_or_else(|| bad("ids 는 항목 id 목록"))?),
            Some(_) => return Err(bad(format!("ids 는 항목 id 1개부터 {MOVE_IDS}개까지의 목록"))),
        };
        let Some(ids) = many else {
            let (id, parent, before) = (need_int(&d, "id")?, need_int(&d, "parent")?, opt_int(&d, "before")?);
            return self.sj(&format!("select manuscript.move({w}, {id}, {parent}, {})", lit_int(before))).await;
        };
        let (parent, before) = (need_int(&d, "parent")?, opt_int(&d, "before")?);
        self.sj(&format!("select manuscript.move_many({w}, {ids}, {parent}, {})", lit_int(before))).await
    }

    /// 원고(`book`) 안의 시트를 자료집(`library`)으로 옮긴다. `apply` 가 참이 아니면 옮길 시트만 보여 주고 쓰지 않는다.
    /// 옮기면 원고에서 자료집으로 참조 연결도 건다. 하나라도 거절되면 아무것도 옮기지 않는다.
    pub async fn ms_shelve(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let (book, library) = (need_int(&d, "book")?, need_int(&d, "library")?);
        let apply = match d.get("apply") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(bad("apply 는 true 또는 false")),
        };
        self.sj(&format!("select manuscript.shelve({w}, {book}, {library}, {apply})")).await
    }

    /// 원고와 그 나무의 글을 완전히 지운다(소유자만). `apply` 가 참이 아니면 지울 수만 보여 준다.
    /// 자료집으로 옮긴 시트처럼 나무 밖에 있는 항목은 지우지 않고 원고와의 소속만 끊는다(`kept`).
    /// `inside` 를 주면 나무의 글 수가 그와 다를 때 지우지 않는다(409 purge_changed).
    pub async fn ms_purge(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let id = need_int(&d, "id")?;
        let reason = need_reason(&d)?;
        let inside = opt_int(&d, "inside")?.map_or("null".to_owned(), |n| n.to_string());
        self.sj(&format!("select manuscript.purge_book({w}, {id}, {inside}, {}, {})", lit_str(&reason), lit_bool(is_true(&d, "apply"))))
            .await
    }

    /// 휴지통 비우기(`id` 가 원고·자료집)와 아래에 글이 있는 휴지통 글의 완전 삭제(`id` 가 휴지통의 글). 소유자만 한다.
    /// `apply` 가 참이 아니면 지울 글 수·글자 수·스냅샷 수와 앞의 제목 다섯만 보여 준다.
    /// `inside` 를 주면 지울 글 수가 그와 다를 때 지우지 않는다(409 purge_changed).
    pub async fn ms_purge_trash(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let id = need_int(&d, "id")?;
        let reason = need_reason(&d)?;
        let inside = opt_int(&d, "inside")?.map_or("null".to_owned(), |n| n.to_string());
        self.sj(&format!("select manuscript.purge_trash({w}, {id}, {inside}, {}, {})", lit_str(&reason), lit_bool(is_true(&d, "apply"))))
            .await
    }

    /// 원고 틀 셋(원고, 원고 글, 자료집)을 올린다. 이미 있으면 그대로 둔다.
    pub async fn ms_init(&self, d: D) -> R {
        let w = self.writer(&d)?;
        self.sj(&format!("select manuscript.init({w})")).await
    }

    pub async fn ms_renumber(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let order = match d.get("order") {
            None | Some(Value::Null) => "null".to_owned(),
            Some(Value::List(ids)) => id_array(ids).ok_or_else(|| bad("order 는 항목 id 목록"))?,
            Some(_) => return Err(bad("order 는 항목 id 목록")),
        };
        self.sj(&format!("select manuscript.renumber({w}, {}, {order})", need_int(&d, "parent")?)).await
    }

    pub async fn ms_snap(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let (label, memo) = (lit_opt(opt_str(&d, "label")?), lit_opt(opt_str(&d, "memo")?));
        self.sj(&format!("select manuscript.snap({w}, {}, {label}, {memo})", need_int(&d, "id")?)).await
    }

    /// 스냅샷 이름만 바꾼다(`label`, 없거나 비면 이름 없는 스냅샷). 본문과 글은 그대로다.
    pub async fn ms_snap_rename(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let label = lit_opt(opt_str(&d, "label")?);
        self.sj(&format!("select manuscript.snapshot_rename({w}, {}, {label})", need_int(&d, "id")?)).await
    }

    pub async fn ms_restore(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let (id, ev) = (need_int(&d, "id")?, need_int(&d, "expected_version")?);
        self.ms_write(
            &format!("select manuscript.restore({w}, {id}, {ev})"),
            &format!("select item_id from manuscript.snapshots where id = {id}"),
        )
        .await
    }

    /// 제안을 만든다. 본문은 그대로다. `expected_version` 은 봇이 읽은 버전이다.
    pub async fn ms_propose(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let (id, ev) = (need_int(&d, "id")?, need_int(&d, "expected_version")?);
        let field = match opt_str(&d, "field")? {
            None => "body",
            Some(f @ ("body" | "synopsis")) => f,
            Some(_) => return Err(bad("field 는 body 또는 synopsis")),
        };
        // 빈 글도 제안이다(지우자는 제안)
        let Some(Value::Str(text)) = d.get("text") else { return Err(bad("text 가 없음")) };
        let note = lit_opt(opt_str(&d, "note")?);
        let sql = format!("select manuscript.propose({w}, {id}, {ev}, {}, {}, {note})", lit_str(field), lit_str(text));
        self.ms_write(&sql, &id.to_string()).await
    }

    pub async fn ms_proposals(&self, q: &Q) -> R {
        let status = match first(q, "status") {
            None => None,
            Some(s) if STATUSES.contains(&s) => Some(s),
            Some(_) => return Err(bad("status 는 open, accepted, rejected")),
        };
        self.sj(&format!("select manuscript.proposal_list({}, {})", need_id(q)?, lit_opt(status))).await
    }

    /// 제안 하나와 조각. 글 전체(`before_text`, `proposed_text`)는 `full=1` 일 때만 싣는다.
    pub async fn ms_proposal(&self, q: &Q) -> R {
        let p = self.sj(&format!("select manuscript.proposal({})", need_id(q)?)).await?;
        let before = text(&p, "before_text")?;
        let all = pieces(before, text(&p, "proposed_text")?);
        let (list, marks) = (pieces_json(before, &all), marks_json(before, &all));
        let mut out = into_dict(p.clone())?;
        if first(q, "full") != Some("1") {
            for k in ["before_text", "proposed_text", "applied_text"] {
                out.shift_remove(k);
            }
        }
        out.insert("pieces".into(), list);
        out.insert("marks".into(), marks);
        Ok(Value::Dict(out))
    }

    /// 수락. `pieces` 는 넣을 조각 번호이고 없으면 전부다. DB 가 스냅샷을 먼저 남기고 넣는다.
    /// `expected_version` 은 넣는 쪽이 본 버전이다(없어도 된다). 제안이 읽은 버전과 다르면 본 글이 제안의 앞 글이 아니라서 넣지 않는다.
    /// 지금 글이 제안이 읽은 버전인지는 DB 가 본다.
    pub async fn ms_accept(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let (id, seen) = (need_int(&d, "id")?, opt_int(&d, "expected_version")?);
        let p = self.sj(&format!("select manuscript.proposal({id})")).await?;
        let item_sql = format!("select item_id from manuscript.proposals where id = {id}");
        // 닫힌 제안은 DB 가 proposal_closed 로 답하게 둔다
        let read = py::str_of(at(&p, "base_version")?);
        if seen.is_some_and(|v| v.to_string() != read) && text(&p, "status")? == "open" {
            return Err(self.ms_conflict(&item_sql).await);
        }
        let before = text(&p, "before_text")?;
        let all = pieces(before, text(&p, "proposed_text")?);
        let wrong = || bad(format!("pieces 는 1부터 {}까지의 조각 번호 목록", all.len()));
        let pick: Vec<usize> = match d.get("pieces") {
            None | Some(Value::Null) => (0..all.len()).collect(),
            Some(Value::List(ns)) if !ns.is_empty() => {
                let mut pick = Vec::with_capacity(ns.len());
                for n in ns {
                    let Value::Int(n) = n else { return Err(wrong()) };
                    match n.parse::<usize>() {
                        Ok(n) if (1..=all.len()).contains(&n) => pick.push(n - 1),
                        _ => return Err(wrong()),
                    }
                }
                pick
            }
            Some(_) => return Err(wrong()),
        };
        let sql = format!("select manuscript.accept({w}, {id}, {})", lit_str(&merged(before, &all, &pick)));
        self.ms_write(&sql, &item_sql).await
    }

    /// 쓰기 문만 지나 본다. 아무것도 남기지 않는다. 가져오기 미리 보기가 글마다 보내서,
    /// 비밀값으로 보여 422 로 거절될 글을 적용 전에 안다(검사는 `http::serve` 가 모든 쓰기에 한다).
    pub async fn ms_check(&self, _d: D) -> R {
        Ok(Value::dict([("ok", Value::Bool(true))]))
    }

    /// 그릇의 자유 배치 자리. 화면은 아직 없고 가져오기가 채워 둔다.
    pub async fn ms_spots(&self, q: &Q) -> R {
        self.sj(&format!("select manuscript.spots_of({})", need_id(q)?)).await
    }

    /// 자리를 둔다. `spots` 는 `{"<글 id>": [x, y]}` 이고 값이 null 이면 그 자리를 지운다. 항목 버전은 오르지 않는다.
    pub async fn ms_put_spots(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let Some(spots @ Value::Dict(_)) = d.get("spots") else { return Err(bad("spots 가 객체가 아님")) };
        self.sj(&format!("select manuscript.put_spots({w}, {}, {})", need_int(&d, "id")?, jsonb(spots))).await
    }

    /// 지적을 올린다(073). 본문은 그대로다. `expected_version` 은 봇이 읽은 버전이고 다르면 지금 항목을 붙인 409 다.
    /// `items` 는 `[{"kind", "quote", "against"?, "note"?}]` 이고 문장(`quote`)은 지금 본문에 글자 그대로 있어야 한다.
    pub async fn ms_find_add(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let (id, ev) = (need_int(&d, "id")?, need_int(&d, "expected_version")?);
        let Some(rows @ Value::List(_)) = d.get("items") else { return Err(bad("items 가 목록이 아님")) };
        self.ms_write(&format!("select manuscript.find_add({w}, {id}, {ev}, {})", jsonb(rows)), &id.to_string()).await
    }

    /// 한 글의 지적. 줄마다 지금 본문에 그 문장이 있는지(`found`)와 어긋난 글의 제목이 붙는다.
    pub async fn ms_findings(&self, q: &Q) -> R {
        let status = match first(q, "status") {
            None => None,
            Some(s) if FINDING_STATUSES.contains(&s) => Some(s),
            Some(_) => return Err(bad("status 는 open, fixed, skipped")),
        };
        self.sj(&format!("select manuscript.finding_list({}, {})", need_id(q)?, lit_opt(status))).await
    }

    /// 지적에 표시한다: `fixed`(고침), `skipped`(넘김), `open`(다시 열기). 본문은 바뀌지 않는다.
    pub async fn ms_finding_set(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let status = match opt_str(&d, "status")? {
            Some(s) if FINDING_STATUSES.contains(&s) => s,
            _ => return Err(bad("status 는 open, fixed, skipped")),
        };
        self.sj(&format!("select manuscript.finding_set({w}, {}, {})", need_int(&d, "id")?, lit_str(status))).await
    }

    pub async fn ms_reject(&self, d: D) -> R {
        let w = self.writer(&d)?;
        self.sj(&format!("select manuscript.reject({w}, {}, {})", need_int(&d, "id")?, lit_opt(opt_str(&d, "note")?))).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(all: &[Piece]) -> Vec<(usize, usize, Vec<String>)> {
        all.iter().map(|p| (p.at, p.del, p.add.iter().map(|s| (*s).to_owned()).collect())).collect()
    }

    #[test]
    fn pieces_and_merge() {
        let before = "가\n나\n다\n라\n마";
        let after = "가\n나2\n다\n새 줄\n라\n마";
        let all = pieces(before, after);
        assert_eq!(shape(&all), vec![(1, 1, vec!["나2".to_owned()]), (3, 0, vec!["새 줄".to_owned()])]);
        assert_eq!(merged(before, &all, &[0, 1]), after);
        assert_eq!(merged(before, &all, &[]), before);
        assert_eq!(merged(before, &all, &[0]), "가\n나2\n다\n라\n마");
        assert_eq!(merged(before, &all, &[1]), "가\n나\n다\n새 줄\n라\n마");
        assert!(pieces(before, before).is_empty());
    }

    #[test]
    fn pieces_at_the_edges() {
        // 이어 쓰기는 끝에 붙는 조각 하나, 다 지우기는 빼기만 하는 조각 하나다
        let all = pieces("가\n나", "가\n나\n다\n라");
        assert_eq!(shape(&all), vec![(2, 0, vec!["다".to_owned(), "라".to_owned()])]);
        assert_eq!(merged("가\n나", &all, &[0]), "가\n나\n다\n라");
        let all = pieces("가\n나", "");
        assert_eq!(merged("가\n나", &all, &[0]), "");
        let all = pieces("", "첫 줄");
        assert_eq!(merged("", &all, &[0]), "첫 줄");
        // 끝의 줄바꿈도 줄이라 그대로 돌아온다
        let all = pieces("가\n", "가\n나\n");
        assert_eq!(merged("가\n", &all, &[0]), "가\n나\n");
    }

    #[test]
    fn long_text_falls_back_to_one_piece() {
        let a: String = (0..1100).map(|i| format!("a{i}\n")).collect();
        let b: String = (0..1100).map(|i| format!("b{i}\n")).collect();
        let all = pieces(&a, &b);
        assert_eq!(all.len(), 1);
        assert_eq!(merged(&a, &all, &[0]), b);
    }
}
