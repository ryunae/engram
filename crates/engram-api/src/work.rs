//! 작업판 쓰기. 버전을 받지 않는다. DB 가 일을 잠그고 읽어서 쓴다.

use std::sync::Arc;

use engram_core::json::Value;
use engram_core::pg::{lit_bool, lit_opt, lit_str};
use engram_core::{py, session_ok};

use crate::App;
use crate::args::{first, jsonb, need_id, need_int, need_limit, need_str, opt_int, opt_str};
use crate::fail::{D, Fail, Q, R, bad, reject};
use crate::reads::ACTOR_RULE;
use crate::value::{at, dict_of, int_of};

fn lit_int(n: Option<i64>) -> String {
    n.map_or("null".to_owned(), |v| v.to_string())
}

impl App {
    fn known_actor(&self, name: &Value) -> bool {
        let actors = self.raw.get("engram_actors").and_then(toml::Value::as_array);
        matches!(name, Value::Str(s) if actors.is_some_and(|list| list.iter().any(|a| a.as_str() == Some(s))))
    }

    /// claim·post·done·release·report. force 는 소유자만 보낸다.
    /// done 의 report(본문 맨 위 보고)와 result(PR 이 아닌 결과 주소), report 의 report 는 노션 「봇 규칙」의 끝 모양이다.
    pub async fn work_write(self: &Arc<Self>, op: &str, d: D) -> R {
        let w = if need_flag(&d, "force")? { self.owner(&d)? } else { self.writer(&d)? };
        let w = format!("{w}, {}", lit_str(need_session(&d)?));
        let actor = self.actor(&d)?;
        let mine = lit_bool(Some(actor) == self.owner_actor());
        let tail = format!("{}, {}", lit_opt(opt_str(&d, "source_key")?), lit_opt(opt_str(&d, "text")?));
        let item = need_int(&d, "id")?;
        if self.outside_actor(actor) && self.hidden(item).await? {
            return Err(reject("not_found"));
        }
        let args = match op {
            "claim" => format!("{}, {}, {tail}", lit_int(opt_int(&d, "ttl")?), lit_bool(need_flag(&d, "force")?)),
            "post" => format!("{}, {tail}, {mine}", jsonb(d.get("fields").unwrap_or(&Value::Dict(D::new())))),
            "done" => format!(
                "{}, {tail}, {mine}, {}, {}",
                lit_str(need_str(&d, "evidence")?),
                lit_opt(opt_str(&d, "report")?),
                lit_opt(opt_str(&d, "result")?)
            ),
            "report" => lit_str(need_str(&d, "report")?),
            _ => format!("{tail}, {mine}"),
        };
        let out = self.sj(&format!("select core.work_{op}({w}, {item}, {args})")).await?;
        let m = dict_of(&out)?;
        if !m.get("replayed").is_some_and(py::truthy) {
            self.index_later(m.get("document_id"));
        }
        Ok(out)
    }

    pub async fn work_touch(&self, d: D) -> R {
        let w = format!("{}, {}", self.writer(&d)?, lit_str(need_session(&d)?));
        self.sj(&format!("select core.work_touch({w}, {}, {})", lit_int(opt_int(&d, "ttl")?), lit_bool(need_flag(&d, "end")?))).await
    }

    /// 바깥 이름표(`outside_actor`)가 못 닿는 항목인가. remote 읽기와 같은 판정이다(`core.area_hidden`).
    async fn hidden(&self, id: impl std::fmt::Display) -> R<bool> {
        Ok(self.pg.scalar(&format!("select core.area_hidden({id}, {})", crate::reads::hide_sql())).await? == "t")
    }

    /// 프로젝트를 안 주면 이 저장소의 프로젝트다(`core.repo_project`: 프로젝트의 칸 「저장소」, 없으면 취소 안 된 가장 최근 일). 없으면 묻게 한다.
    /// `outside` 면(바깥 이름표) 가린 프로젝트는 없는 프로젝트와 같다: 맞는 이름도, 후보도, 저장소의 프로젝트도 못 된다.
    /// 그래서 거절만 보고는 가린 프로젝트가 있는지 알 수 없다.
    async fn work_project(&self, name: Option<&str>, repo: Option<&str>, outside: bool) -> R {
        let hide = if outside { crate::reads::hide_sql() } else { "'{}'::text[]".to_owned() };
        if let Some(name) = name.filter(|n| !n.is_empty()) {
            let out = self
                .sj(&format!(
                    "select case when not r ? 'id' then jsonb_build_object('candidates', coalesce((select jsonb_agg(c order by n) \
                         from jsonb_array_elements(r -> 'candidates') with ordinality x (c, n) \
                         where not core.area_hidden((c ->> 'id')::bigint, {hide})), '[]')) \
                     when core.area_hidden((r ->> 'id')::bigint, {hide}) then '{{\"candidates\": []}}'::jsonb else r end \
                     from core.resolve_project({}) r",
                    lit_str(name)
                ))
                .await?;
            if let Some(candidates) = dict_of(&out)?.get("candidates") {
                let body = [("project".to_owned(), Value::str(name)), ("candidates".to_owned(), candidates.clone())];
                return Err(Fail::Reject("unknown_project".into(), body.into_iter().collect()));
            }
            return at(&out, "id").cloned();
        }
        let found = match repo {
            Some(repo) => {
                self.pg
                    .scalar(&format!("select p from core.repo_project({}) p where not core.area_hidden(p, {hide})", lit_str(repo)))
                    .await?
            }
            None => String::new(),
        };
        if found.is_empty() {
            let body = [("project".to_owned(), Value::Null), ("candidates".to_owned(), Value::List(Vec::new()))];
            return Err(Fail::Reject("unknown_project".into(), body.into_iter().collect()));
        }
        int_of(&found)
    }

    pub async fn work_add(self: &Arc<Self>, d: D) -> R {
        let w = format!("{}, {}", self.writer(&d)?, lit_str(need_session(&d)?));
        let outside = self.outside_actor(self.actor(&d)?);
        let items = match d.get("items") {
            Some(Value::List(items)) if (1..=100).contains(&items.len()) && items.iter().all(|it| matches!(it, Value::Dict(_))) => items,
            _ => return Err(bad("items 는 항목 1~100개")),
        };
        let mut keys: Vec<&str> = Vec::new();
        for it in items {
            let it = dict_of(it)?;
            if it.contains_key("key") {
                keys.push(need_str(it, "key")?);
            }
        }
        let mut twice: Vec<&str> = keys.iter().copied().filter(|k| keys.iter().filter(|x| x == &k).count() > 1).collect();
        if !twice.is_empty() {
            twice.sort_unstable();
            twice.dedup();
            let list = Value::List(twice.into_iter().map(Value::str).collect());
            return Err(bad(format!("key 가 겹침: {}", py::repr(&list))));
        }
        let repo = match d.get("repo") {
            Some(v) if py::truthy(v) => Some(need_repo(Some(v))?),
            _ => None,
        };
        let project = self.work_project(opt_str(&d, "project")?, repo.as_deref(), outside).await?;
        let mut rows = Vec::with_capacity(items.len());
        let mut after_ids: Vec<String> = Vec::new();
        for it in items {
            let mut row = D::new();
            for k in ["repo", "ref", "for"] {
                if let Some(v) = d.get(k).filter(|v| py::truthy(v)) {
                    row.insert(k.to_owned(), v.clone());
                }
            }
            for (k, v) in dict_of(it)? {
                row.insert(k.clone(), v.clone());
            }
            // 바깥 이름표가 만든 일은 맡길 봇을 안 주면 자기 몫이다(노션 「봇 규칙」: 새 봇 할 일의 담당은 그 봇).
            // 저장소 없는 일도 작업판 일이 되어(core.work_task) 사람 할 일 목록에 섞이지 않는다
            if outside && !row.get("for").is_some_and(py::truthy) {
                row.insert("for".into(), Value::str(self.actor(&d)?));
            }
            row.insert("project_id".into(), project.clone());
            need_str(&row, "title")?;
            if let Some(v) = row.get("repo").filter(|v| py::truthy(v)) {
                let fixed = match v {
                    Value::Str(s) => need_repo_str(s)?,
                    _ => return Err(bad("repo 는 owner/name")),
                };
                row.insert("repo".into(), Value::Str(fixed));
            }
            if let Some(v) = row.get("for").filter(|v| py::truthy(v))
                && !self.known_actor(v)
            {
                return Err(reject("unknown_actor"));
            }
            let empty = Value::List(Vec::new());
            let after = row.get("after").unwrap_or(&empty);
            let Value::List(after) = after else { return Err(bad("after 는 목록")) };
            for a in after {
                let known = matches!(a, Value::Str(s) if keys.contains(&s.as_str())) || matches!(a, Value::Int(_));
                if !known {
                    return Err(bad(format!("after 를 모름: {}", py::str_of(a))));
                }
                // DB 가 받는 번호 모양만 미리 본다. 다른 모양은 DB 가 invalid_change 로 거절한다
                if let Value::Int(n) = a
                    && (1..=18).contains(&n.len())
                    && n.bytes().all(|b| b.is_ascii_digit())
                {
                    after_ids.push(n.clone());
                }
            }
            rows.push(Value::Dict(row));
        }
        // 바깥 이름표의 선행 번호: 가린 일은 없는 번호와 같은 거절(invalid_link)이다. 만들기 전에 보니 되풀이(같은 key)에서도 같다
        if outside && !after_ids.is_empty() {
            let list = after_ids.join(",");
            let hide = crate::reads::hide_sql();
            let seen = self
                .pg
                .scalar(&format!(
                    "select bool_and(exists (select 1 from core.items i where i.id = x) and not core.area_hidden(x, {hide})) \
                     from unnest(array[{list}]::bigint[]) x"
                ))
                .await?;
            if seen != "t" {
                return Err(reject("invalid_link"));
            }
        }
        let out = self
            .sj(&format!(
                "select core.work_add({w}, {}, {}, {})",
                jsonb(&Value::List(rows)),
                lit_opt(opt_str(&d, "source_key")?),
                lit_opt(opt_str(&d, "text")?)
            ))
            .await?;
        if !py::truthy(at(&out, "replayed")?) {
            self.index_later(Some(at(&out, "document_id")?));
        }
        Ok(out)
    }
}

/// 작업판 읽기(GET /work, /work/start, /work/now, /work/board, /work/overview, /work/unsaid).
impl App {
    pub async fn work(&self, q: &Q) -> R {
        let repo = q.get("repo").map(|_| need_repo_str(first(q, "repo").unwrap_or(""))).transpose()?;
        let lit_repo = lit_opt(repo.as_deref());
        if q.contains_key("id") {
            return self.sj(&format!("select core.work_view({}, {lit_repo})", need_id(q)?)).await;
        }
        if q.contains_key("name") {
            return self.named(q, &format!("core.work_view({{}}, {lit_repo})")).await;
        }
        if repo.is_none() {
            return Err(bad("id, name, repo 중 하나가 없음"));
        }
        self.sj(&format!("select core.work_view(null, {lit_repo})")).await
    }

    /// remote 범위의 `/work`(바깥 문의 작업판 목록). `core.work_view` 와 같은 일을 같은 차례로 고르되, 가린 일
    /// (`core.area_hidden`: 태그, 프로젝트, 영역, 큰 영역)은 300개로 자르기 전에 빼서 `more` 에도 세지 않는다.
    /// 줄에는 목록 글(`engram-cli work list`)이 쓰는 칸만 싣는다: id, title, status, stage, assignee, until, live,
    /// props 의 for·pr·kind. 마지막 글, 세션, 선행 번호, 날짜, 나머지 칸(막힌 까닭, 가지, 저장소 등)은 없다.
    /// 밖의 선행(outside)도 가린 일은 뺀다. 없는 프로젝트와 가린 프로젝트는 같은 답이다(번호는 not_found,
    /// 이름은 후보 없는 unknown_project). 그래서 가린 프로젝트가 있는지 알 수 없다.
    /// `open=1` 은 프로젝트를 가리지 않고 저장소가 있는 열린 일(끝나거나 취소된 것 빼고)을 저장소·번호 차례로 준다.
    /// 드라이브 우편함의 「읽을 것」 목록(`engram-inbox`)이 쓴다. 그때만 줄에 저장소(`repo`)가 붙는다.
    pub async fn work_remote(&self, q: &Q) -> R {
        let hide = crate::reads::hide_sql();
        let (root, pick, order, row_more) = if q.contains_key("open") {
            if first(q, "open") != Some("1") || ["id", "name", "repo"].iter().any(|k| q.contains_key(*k)) {
                return Err(bad("open 은 1 이고 id, name, repo 와 같이 쓰지 않음"));
            }
            (
                "null".to_owned(),
                "s.status not in ('done', 'cancelled') and i.props ? 'repo'".to_owned(),
                "i.props ->> 'repo', s.id",
                ", 'repo', t.props -> 'repo'",
            )
        } else {
            let (root, repo) = self.work_remote_place(q, &hide).await?;
            let pick = format!(
                "s.status <> 'cancelled' \
                 and ({root}::bigint is null or i.project_id in (select id from tree) or i.id in (select core.member_ids({root}::bigint))) \
                 and ({repo}::text is null or i.props ->> 'repo' = {repo}::text)"
            );
            let order = "s.status = 'done', \
                         case when s.status = 'done' then (select max(e.occurred_at) from core.item_events e \
                                                            where e.item_id = s.id and e.changes ? 'status') end desc, \
                         s.id";
            (root, pick, order, "")
        };
        self.sj(&format!(
            "select set_config('TimeZone', core.tz(), false);\n\
             with recursive tree (id) as (select {root}::bigint \
                 union select l.from_id from core.links l join tree on l.to_id = tree.id and l.kind = 'parent'), \
             picked as (select array( \
                 select s.id from core.state_at('infinity') s join core.items i on i.id = s.id \
                  where s.kind = 'task' and {pick} and not core.area_hidden(s.id, {hide}) \
                  order by {order}) as every), \
             shown as (select every, every[1:300] as ids from picked) \
             select jsonb_build_object( \
               'items', (select coalesce(jsonb_agg(jsonb_build_object('id', t.id, 'title', t.title, 'status', t.status, 'stage', t.stage, \
                           'assignee', t.assignee, 'until', t.until, 'live', t.live, \
                           'props', jsonb_strip_nulls(jsonb_build_object('for', t.props -> 'for', 'pr', t.props -> 'pr', 'kind', t.props -> 'kind')){row_more}) \
                           order by array_position(shown.ids, t.id)), '[]') from core.work_tasks(shown.ids) t), \
               'outside', (select coalesce(jsonb_agg(jsonb_build_object('id', s.id, 'title', s.title, 'status', s.status) order by s.id), '[]') \
                             from core.state_at('infinity') s \
                            where s.id in (select l.to_id from core.links l where l.from_id = any (shown.ids) and l.kind = 'depends_on') \
                              and s.id <> all (shown.ids) and not core.area_hidden(s.id, {hide})), \
               'more', cardinality(shown.every) - cardinality(shown.ids)) \
             from shown"
        ))
        .await
    }

    /// `/work`(remote)의 자리: 프로젝트 뿌리 번호(SQL 글, 없으면 null)와 저장소(SQL 글).
    async fn work_remote_place(&self, q: &Q, hide: &str) -> R<(String, String)> {
        let repo = q.get("repo").map(|_| need_repo_str(first(q, "repo").unwrap_or(""))).transpose()?;
        let root = if q.contains_key("id") {
            let id = need_id(q)?;
            let seen = self
                .pg
                .scalar(&format!(
                    "select exists (select 1 from core.items where id = {id} and kind = 'project') and not core.area_hidden({id}, {hide})"
                ))
                .await?;
            if seen != "t" {
                return Err(reject("not_found"));
            }
            id.to_string()
        } else if q.contains_key("name") {
            let name = crate::args::need_name(q)?;
            let found = self
                .pg
                .scalar(&format!(
                    "select r ->> 'id' from core.resolve_project({}) r where r ? 'id' and not core.area_hidden((r ->> 'id')::bigint, {hide})",
                    lit_str(name)
                ))
                .await?;
            if found.is_empty() {
                let body = [("project".to_owned(), Value::str(name)), ("candidates".to_owned(), Value::List(Vec::new()))];
                return Err(Fail::Reject("unknown_project".into(), body.into_iter().collect()));
            }
            int_of(&found)?;
            found
        } else if repo.is_some() {
            "null".to_owned()
        } else {
            return Err(bad("id, name, repo 중 하나가 없음"));
        };
        Ok((root, lit_opt(repo.as_deref())))
    }

    pub async fn work_start(&self, q: &Q) -> R {
        let actor = self.need_actor(q)?;
        let session = need_query_session(q)?;
        let repo = q.get("repo").map(|_| need_repo_str(first(q, "repo").unwrap_or(""))).transpose()?;
        let limit = need_limit(q, 50, 50, "limit")?;
        self.sj(&format!("select core.work_start({}, {}, {}, {limit})", lit_str(actor), lit_str(session), lit_opt(repo.as_deref()))).await
    }

    pub async fn work_now(&self, _q: &Q) -> R {
        self.sj(&format!("select core.work_now({})", lit_opt(self.owner_actor()))).await
    }

    /// 개발 화면의 저장소 보드(`core.work_board`). repo 는 owner/name 이어야 한다.
    pub async fn work_board(&self, q: &Q) -> R {
        let repo = need_repo_str(first(q, "repo").unwrap_or(""))?;
        self.sj(&format!("select core.work_board({})", lit_str(&repo))).await
    }

    pub async fn work_overview(&self, _q: &Q) -> R {
        self.sj("select core.work_overview()").await
    }

    fn need_actor<'q>(&self, q: &'q Q) -> R<&'q str> {
        let actor = first(q, "actor").unwrap_or("");
        if self.readable_actor(actor) { Ok(actor) } else { Err(bad(ACTOR_RULE)) }
    }

    pub async fn work_unsaid(&self, q: &Q) -> R {
        let actor = self.need_actor(q)?;
        let session = need_query_session(q)?;
        self.sj(&format!("select core.work_unsaid({}, {})", lit_str(actor), lit_str(session))).await
    }
}

fn need_query_session(q: &Q) -> R<&str> {
    let session = first(q, "session").unwrap_or("");
    if session.is_empty() || session_ok(session) { Ok(session) } else { Err(bad("session 은 영문, 숫자, ._- 64자까지")) }
}

// 작업판 요청 칸 검사.

pub fn need_session(d: &D) -> R<&str> {
    match d.get("session") {
        None => Ok(""),
        Some(Value::Str(v)) if v.is_empty() || session_ok(v) => Ok(v),
        Some(_) => Err(bad("session 은 영문, 숫자, ._- 64자까지")),
    }
}

pub fn need_flag(d: &D, k: &str) -> R<bool> {
    match d.get(k) {
        None => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(bad(format!("{k} 는 true 또는 false"))),
    }
}

fn repo_part(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

pub fn need_repo(v: Option<&Value>) -> R<String> {
    match v {
        Some(Value::Str(s)) => need_repo_str(s),
        _ => Err(bad("repo 는 owner/name")),
    }
}

pub fn need_repo_str(s: &str) -> R<String> {
    match s.split_once('/') {
        Some((owner, name)) if repo_part(owner) && repo_part(name) => Ok(s.to_ascii_lowercase()),
        _ => Err(bad("repo 는 owner/name")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repos() {
        assert_eq!(need_repo_str("Ryu/Engram.x").unwrap(), "ryu/engram.x");
        for bad_repo in ["a", "a/", "/b", "a/b/c", "a b/c", "가/b"] {
            assert!(need_repo_str(bad_repo).is_err(), "{bad_repo}");
        }
    }
}
