//! `engram.common.Pg`. `psql` 을 `tokio-postgres` 로 바꿨고 돌려주는 글자는 `psql -At` 그대로다.
//! 쓴 연결은 `discard all` 로 세션을 비운 뒤 다시 쓴다. 쿼리를 보낸 뒤 실패하면 다시 하지 않는다. 새 연결은 함수 준비를 처음부터 해 무거운 쿼리마다 수십 ms 가 더 든다.
//! 값은 모두 `lit` 의 base64 로 SQL 에 들어간다.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tokio::sync::Semaphore;
use tokio_postgres::error::{DbError, ErrorPosition};
use tokio_postgres::{Client, Config, NoTls, SimpleQueryMessage};

use crate::json::{self, Value};
use crate::{expand, py};

const CONNECT: Duration = Duration::from_secs(3);
const EXECUTE: Duration = Duration::from_secs(120);
/// DB 가 문장을 스스로 끊는 시간. `EXECUTE` 보다 짧다. 손님이 먼저 포기하면 연결만 끊기고 서버의 문장은 계속 돌 수 있다.
const STATEMENT_MS: u64 = 110_000;
/// `Pg` 하나가 한 번에 여는 연결 수. 넘는 쿼리는 줄을 서고, 기다린 시간도 `EXECUTE` 에 든다.
// ponytail: 상수 16. 느린 쿼리(`/find`)가 자리를 채워 다른 요청이 줄 서는 것이 sim `limit` 단계나 요청 로그에 보이면 올린다.
// PostgreSQL `max_connections`(기본 100)에서 운영 도구와 `/health` 몫을 뺀 수는 넘기지 않는다.
const SLOTS: usize = 16;
/// 쉬게 두는 연결 수의 끝. 쿼리 자리(`SLOTS`)와 `/health` 몫을 합친 만큼이면 넘칠 일이 없다.
const IDLE: usize = SLOTS + 2;

tokio::task_local! {
    /// 이 쓰기가 owner 범위 토큰으로 왔나. API 가 쓰기 하나를 이 안에서 돌린다(`http::serve`).
    /// 참이면 그 동안의 쿼리는 트랜잭션 안에서 `engram.owner` 를 켠다. 기억 확인은 이것만 본다(`core.memory_confirm`).
    pub static OWNER_WRITE: bool;
}

/// 문장 앞에 붙여 `engram.owner` 를 켠다. 줄을 내지 않아 `json`·`scalar` 의 답이 그대로다.
const OWNER_ON: &str = "do $$ begin perform set_config('engram.owner', 'on', true); end $$;\n";

#[derive(Debug, PartialEq)]
pub enum PgFail {
    /// `KbReject`. DB 문지기가 거부한 쓰기.
    Reject(String),
    /// `PgError`.
    Error,
    /// `subprocess.TimeoutExpired`.
    Timeout,
    /// `json.loads` 가 못 읽은 답.
    NotJson,
}

pub fn lit_str(s: &str) -> String {
    format!("convert_from(decode('{}', 'base64'), 'UTF8')", STANDARD.encode(s))
}

pub fn lit_opt(s: Option<&str>) -> String {
    s.map_or("null".into(), lit_str)
}

pub fn lit_bool(b: bool) -> String {
    (if b { "true" } else { "false" }).into()
}

/// `engram.common.lit`. 문자열은 base64 로만 넣는다. 담을 수 없는 값은 `TypeError` 다.
pub fn lit(v: &Value) -> Result<String, &'static str> {
    match v {
        Value::Null => Ok("null".into()),
        Value::Bool(b) => Ok(lit_bool(*b)),
        Value::Int(n) => Ok(n.clone()),
        Value::Str(s) => Ok(lit_str(s)),
        Value::List(items) => {
            let parts = items.iter().map(lit).collect::<Result<Vec<_>, _>>()?;
            Ok(if parts.is_empty() { "array[]::text[]".into() } else { format!("array[{}]::text[]", parts.join(", ")) })
        }
        Value::Float(_) | Value::Dict(_) => Err("TypeError"),
    }
}

/// `kb_reject:([a-z_]+)` 의 첫 자리.
fn reject_code(text: &str) -> Option<String> {
    text.match_indices("kb_reject:").find_map(|(i, mark)| {
        let tail = &text[i + mark.len()..];
        let end = tail.find(|c: char| !(c.is_ascii_lowercase() || c == '_')).unwrap_or(tail.len());
        (end > 0).then(|| tail[..end].to_owned())
    })
}

/// 지우는 중인 항목을 가리킨 쓰기는 외래키에서 떨어진다(`core.purge_document`). `update or delete` 는 다른 뜻이라 넣지 않는다.
fn gone(code: &str, message: &str) -> bool {
    code == "23503" && message.starts_with("insert or update on table ") && message.contains("_id_fkey\"")
}

fn classify(db: &DbError) -> PgFail {
    let internal = match db.position() {
        Some(ErrorPosition::Internal { query, .. }) => Some(query.as_str()),
        _ => None,
    };
    // DB 가 제한 시간으로 끊은 문장도 손님이 기다리다 포기한 것과 같은 답이다
    if db.code().code() == "57014" {
        return PgFail::Timeout;
    }
    let parts = [Some(db.message()), db.detail(), db.hint(), internal, db.where_()];
    let text = parts.into_iter().flatten().collect::<Vec<_>>().join("\n");
    match reject_code(&text) {
        Some(code) => PgFail::Reject(code),
        None if gone(db.code().code(), db.message()) => PgFail::Reject("not_found".into()),
        None => PgFail::Error,
    }
}

/// 자리를 잡은 뒤에 `work` 를 돈다. `slots` 가 없으면 줄을 서지 않는다.
async fn seated<T>(slots: Option<&Semaphore>, work: impl Future<Output = T>) -> T {
    // 닫지 않는 세마포어라 `acquire` 는 실패하지 않는다
    let _slot = match slots {
        Some(slots) => slots.acquire().await.ok(),
        None => None,
    };
    work.await
}

pub struct Pg {
    config: Config,
    slots: Semaphore,
    /// 쉬는 연결. 쿼리가 성공하고 `discard all` 도 된 연결만 돌아온다.
    idle: std::sync::Mutex<Vec<Client>>,
}

impl Pg {
    /// `db` 는 설정의 `[db]` 다. 비밀번호는 여기서 한 번 읽고, 실패 글에 값을 담지 않는다.
    pub fn new(db: &toml::Table, dbname: Option<&str>) -> Result<Pg, String> {
        let text = |k: &str| db.get(k).and_then(toml::Value::as_str).ok_or_else(|| format!("설정 db.{k} 가 없음"));
        let port = match db.get("port") {
            Some(toml::Value::Integer(n)) => u16::try_from(*n).ok(),
            Some(toml::Value::String(s)) => s.parse().ok(),
            _ => None,
        };
        let raw = std::fs::read_to_string(expand(text("password_file")?)).map_err(|e| format!("비밀번호 파일을 못 읽음: {}", e.kind()))?;
        let mut config = Config::new();
        config
            .host(text("host")?)
            .port(port.ok_or("설정 db.port 가 없음")?)
            .user(text("user")?)
            .password(py::strip(&raw))
            .dbname(match dbname {
                Some(name) => name,
                None => text("name")?,
            })
            .application_name("engram")
            .options(format!("-c statement_timeout={STATEMENT_MS}"))
            .connect_timeout(CONNECT);
        Ok(Pg { config, slots: Semaphore::new(SLOTS), idle: std::sync::Mutex::new(Vec::new()) })
    }

    /// 스크립트 하나를 연결 하나에서 돌리고 `psql -At` 의 stdout 을 돌려준다. 연결을 열기 전에 자리를 잡는다.
    pub async fn run(&self, script: &str) -> Result<String, PgFail> {
        self.exec(script, Some(&self.slots)).await
    }

    async fn exec(&self, script: &str, slots: Option<&Semaphore>) -> Result<String, PgFail> {
        let owned;
        let script = if OWNER_WRITE.try_with(|on| *on).unwrap_or(false) {
            owned = format!("{OWNER_ON}{script}");
            owned.as_str()
        } else {
            script
        };
        let work = seated(slots, async {
            // 쿼리를 보낸 뒤의 실패는 다시 하지 않는다. 서버가 이미 반영했을 수 있어 같은 쓰기가 두 번 들어간다.
            let client = match self.take().await {
                Some(client) => client,
                None => self.connect().await?,
            };
            let got = client.simple_query(script).await;
            self.keep(client, got).await
        });
        let messages = match tokio::time::timeout(EXECUTE, work).await {
            Err(_) => return Err(PgFail::Timeout),
            Ok(Err(e)) => return Err(e.as_db_error().map_or(PgFail::Error, classify)),
            Ok(Ok(messages)) => messages,
        };
        let mut out = String::new();
        for message in &messages {
            if let SimpleQueryMessage::Row(row) = message {
                for i in 0..row.len() {
                    if i > 0 {
                        out.push('|');
                    }
                    out.push_str(row.try_get(i).ok().flatten().unwrap_or(""));
                }
                out.push('\n');
            }
        }
        Ok(out)
    }

    /// 살아 있다고 확인한 쉬는 연결 하나. 쿼리를 보내기 전에 빈 질의로 묻고, 끊긴 것(DB 재시작 등)은 버린다.
    async fn take(&self) -> Option<Client> {
        loop {
            let client = self.idle.lock().unwrap_or_else(std::sync::PoisonError::into_inner).pop()?;
            if !client.is_closed() && client.simple_query("").await.is_ok() {
                return Some(client);
            }
        }
    }

    async fn connect(&self) -> Result<Client, tokio_postgres::Error> {
        let (client, connection) = self.config.connect(NoTls).await?;
        tokio::spawn(connection);
        Ok(client)
    }

    /// 성공한 연결은 세션을 비우고 쉬게 둔다. 임시 표·자문 잠금·설정·prepare·LISTEN 이 다음 쿼리로 넘어가지 않는다.
    /// 끝나지 않은 트랜잭션이 남았으면 `discard all` 이 실패하니 그 연결은 버린다. 실패한 쿼리의 연결도 버린다.
    async fn keep<T>(&self, client: Client, got: Result<T, tokio_postgres::Error>) -> Result<T, tokio_postgres::Error> {
        if got.is_ok() && client.simple_query("discard all").await.is_ok() {
            let mut idle = self.idle.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if idle.len() < IDLE {
                idle.push(client);
            }
        }
        got
    }

    /// select 하나를 JSON 값 하나로 받는다.
    pub async fn json(&self, select_sql: &str) -> Result<Value, PgFail> {
        self.json_by(select_sql, Some(&self.slots)).await
    }

    /// `json` 인데 자리를 잡지 않는다. `/health` 의 `kb.meta` 조회만 쓴다. 요청이 몰려도 상태 확인이 줄 뒤에서 굶지 않게 한다.
    pub async fn json_unbounded(&self, select_sql: &str) -> Result<Value, PgFail> {
        self.json_by(select_sql, None).await
    }

    async fn json_by(&self, select_sql: &str, slots: Option<&Semaphore>) -> Result<Value, PgFail> {
        let out = self.exec(&format!("select coalesce(jsonb_agg(t), '[]')::text from ({select_sql}) t;\n"), slots).await?;
        match py::strip(&out) {
            "" => Ok(Value::List(Vec::new())),
            text => json::loads(text).map_err(|_| PgFail::NotJson),
        }
    }

    /// 마지막 줄을 돌려준다. 끝의 빈 줄은 건너뛰니 null 은 앞 문장의 줄이 될 수 있다.
    pub async fn scalar(&self, sql: &str) -> Result<String, PgFail> {
        let trimmed = py::strip_end(sql).trim_end_matches(';');
        let out = self.run(&format!("{trimmed};\n")).await?;
        let out = out.trim_end_matches('\n');
        Ok(out.rsplit_once('\n').map_or(out, |x| x.1).to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_like_python() {
        assert_eq!(lit(&Value::Null).unwrap(), "null");
        assert_eq!((lit(&Value::Bool(true)).unwrap(), lit(&Value::Bool(false)).unwrap()), ("true".into(), "false".into()));
        assert_eq!(lit(&Value::int(-7)).unwrap(), "-7");
        assert_eq!(lit(&Value::str("가'; drop--")).unwrap(), "convert_from(decode('6rCAJzsgZHJvcC0t', 'base64'), 'UTF8')");
        assert_eq!(lit(&Value::str("")).unwrap(), "convert_from(decode('', 'base64'), 'UTF8')");
        assert_eq!(lit(&Value::List(vec![])).unwrap(), "array[]::text[]");
        assert_eq!(
            lit(&Value::List(vec![Value::str("a"), Value::Null])).unwrap(),
            "array[convert_from(decode('YQ==', 'base64'), 'UTF8'), null]::text[]"
        );
        assert_eq!(lit(&Value::Float(1.5)), Err("TypeError"));
        assert_eq!(lit(&Value::Dict(Default::default())), Err("TypeError"));
        assert_eq!((lit_opt(None), lit_opt(Some("a"))), ("null".into(), lit_str("a")));
    }

    #[test]
    fn rejects_found_like_the_regex() {
        assert_eq!(reject_code("kb_reject:host_mismatch"), Some("host_mismatch".into()));
        assert_eq!(reject_code("앞 kb_reject:a_b1 뒤"), Some("a_b".into()));
        assert_eq!(reject_code("kb_reject: kb_reject:not_found"), Some("not_found".into()));
        assert_eq!(reject_code("kb_reject:A"), None);
        assert_eq!(reject_code("없음"), None);
    }

    #[test]
    fn third_waits_for_a_slot() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        use tokio::sync::Notify;

        async fn settle() {
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
        }
        tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
            let (slots, started, leave) = (Arc::new(Semaphore::new(2)), Arc::new(AtomicUsize::new(0)), Arc::new(Notify::new()));
            let enter = |slots: Option<Arc<Semaphore>>| {
                let (started, leave) = (started.clone(), leave.clone());
                tokio::spawn(async move {
                    seated(slots.as_deref(), async {
                        started.fetch_add(1, SeqCst);
                        leave.notified().await;
                    })
                    .await
                })
            };
            let queued: Vec<_> = (0..3).map(|_| enter(Some(slots.clone()))).collect();
            settle().await;
            assert_eq!(started.load(SeqCst), 2, "자리 2개에 셋째는 기다린다");
            // 자리가 꽉 차 있어도 자리 없이 가는 쿼리는 바로 돈다
            let free = enter(None);
            settle().await;
            assert_eq!(started.load(SeqCst), 3);
            leave.notify_one();
            settle().await;
            assert_eq!(started.load(SeqCst), 4, "하나가 나가면 셋째가 들어온다");
            leave.notify_waiters();
            for task in queued.into_iter().chain([free]) {
                task.await.unwrap();
            }
        });
    }

    #[test]
    fn foreign_keys() {
        let m = r#"insert or update on table "items" violates foreign key constraint "items_project_id_fkey""#;
        assert!(gone("23503", m));
        assert!(!gone("23505", m));
        assert!(!gone("23503", r#"update or delete on table "items" violates foreign key constraint "x_item_id_fkey" on table "x""#));
        assert!(!gone("23503", r#"insert or update on table "items" violates foreign key constraint "items_other_fkey""#));
    }
}
