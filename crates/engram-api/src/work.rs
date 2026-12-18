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

    /// claim·post·done·release. force 는 소유자만 보낸다.
    pub async fn work_write(self: &Arc<Self>, op: &str, d: D) -> R {
        let w = if need_flag(&d, "force")? { self.owner(&d)? } else { self.writer(&d)? };
        let w = format!("{w}, {}", lit_str(need_session(&d)?));
        let actor = self.actor(&d)?;
        let mine = lit_bool(Some(actor) == self.owner_actor());
        let tail = format!("{}, {}", lit_opt(opt_str(&d, "source_key")?), lit_opt(opt_str(&d, "text")?));
        let item = need_int(&d, "id")?;
        let args = match op {
            "claim" => format!("{}, {}, {tail}", lit_int(opt_int(&d, "ttl")?), lit_bool(need_flag(&d, "force")?)),
            "post" => format!("{}, {tail}, {mine}", jsonb(d.get("fields").unwrap_or(&Value::Dict(D::new())))),
            "done" => format!("{}, {tail}, {mine}", lit_str(need_str(&d, "evidence")?)),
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

    /// 프로젝트를 안 주면 이 저장소의 일이 가장 최근에 쓴 프로젝트다. 없으면 묻게 한다.
    async fn work_project(&self, name: Option<&str>, repo: Option<&str>) -> R {
        if let Some(name) = name.filter(|n| !n.is_empty()) {
            let out = self.sj(&format!("select core.resolve_project({})", lit_str(name))).await?;
            if let Some(candidates) = dict_of(&out)?.get("candidates") {
                let body = [("project".to_owned(), Value::str(name)), ("candidates".to_owned(), candidates.clone())];
                return Err(Fail::Reject("unknown_project".into(), body.into_iter().collect()));
            }
            return at(&out, "id").cloned();
        }
        let found = match repo {
            Some(repo) => {
                self.pg
                    .scalar(&format!(
                        "select project_id from core.items where kind = 'task' and props ->> 'repo' = {} \
                         and project_id is not null order by id desc limit 1",
                        lit_str(repo)
                    ))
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
        let project = self.work_project(opt_str(&d, "project")?, repo.as_deref()).await?;
        let mut rows = Vec::with_capacity(items.len());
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
            }
            rows.push(Value::Dict(row));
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
