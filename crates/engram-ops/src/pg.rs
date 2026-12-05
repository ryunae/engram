//! `engram.common.Pg` 의 운영 도구 쪽.
//! psql 처럼 문장을 하나씩 보내고, 실패하면 psql 표준 오류 첫 줄
//! (`psql:<stdin>:<줄>: ERROR:  <코드>: <글>`)을 만든다. 앞선 NOTICE 가 있으면 그 줄이 첫 줄이다.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use engram_core::json::{self, Value};
use engram_core::py;
use engram_core::pyos::PyErr;
use tokio_postgres::error::{DbError, ErrorPosition};
use tokio_postgres::tls::NoTlsStream;
use tokio_postgres::{AsyncMessage, Config, Connection, NoTls, SimpleQueryMessage, Socket};

const CONNECT: Duration = Duration::from_secs(3);
const EXECUTE: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq)]
pub enum Fail {
    /// `KbReject(reason)`.
    Reject(String),
    /// `PgError(첫 줄[:200])`.
    Error(String),
    /// `subprocess.TimeoutExpired`. 잡지 않는 예외 자리다.
    Timeout,
    /// `json.loads` 가 못 읽은 답. 잡지 않는 예외 자리다.
    NotJson,
}

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fail::Reject(r) | Fail::Error(r) => f.write_str(r),
            Fail::Timeout => f.write_str("TimeoutExpired: psql timed out after 120 seconds"),
            Fail::NotJson => f.write_str("JSONDecodeError"),
        }
    }
}

fn ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c as u32 >= 0x80
}

fn ident_cont(c: char) -> bool {
    ident_start(c) || c.is_ascii_digit() || c == '$'
}

/// psql 처럼 `;` 에서 끊는다. 따옴표, `$tag$`, 주석, 괄호 안의 `;` 는 끊지 않는다. `(문장, 끝난 줄)`.
/// ponytail: psql 변수(`:이름`), `\` 명령, `BEGIN ATOMIC` 은 모른다. 마이그레이션에 없다
pub fn statements(script: &str) -> Vec<(String, usize)> {
    let c: Vec<char> = script.chars().collect();
    let (mut out, mut start, mut line, mut depth, mut i) = (Vec::new(), 0, 1, 0i64, 0);
    let mut word = false;
    while i < c.len() {
        let ch = c[i];
        let was_word = word;
        word = false;
        match ch {
            '\n' => {
                line += 1;
                i += 1;
            }
            '-' if c.get(i + 1) == Some(&'-') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                let mut nest = 0;
                while i < c.len() {
                    if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                        nest += 1;
                        i += 2;
                    } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                        nest -= 1;
                        i += 2;
                        if nest == 0 {
                            break;
                        }
                    } else {
                        if c[i] == '\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                }
            }
            '\'' => {
                let escaped = i > 0 && matches!(c[i - 1], 'e' | 'E') && !(i > 1 && ident_cont(c[i - 2]));
                i += 1;
                while i < c.len() {
                    match c[i] {
                        '\\' if escaped => {
                            line += usize::from(c.get(i + 1) == Some(&'\n'));
                            i += 2;
                        }
                        '\'' if c.get(i + 1) == Some(&'\'') => i += 2,
                        '\'' => {
                            i += 1;
                            break;
                        }
                        x => {
                            line += usize::from(x == '\n');
                            i += 1;
                        }
                    }
                }
            }
            '"' => {
                i += 1;
                while i < c.len() {
                    if c[i] == '"' && c.get(i + 1) == Some(&'"') {
                        i += 2;
                        continue;
                    }
                    if c[i] == '"' {
                        i += 1;
                        break;
                    }
                    if c[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
            '$' if !was_word => {
                let mut j = i + 1;
                if c.get(j).is_some_and(|x| ident_start(*x)) {
                    j += 1;
                    while c.get(j).is_some_and(|x| ident_start(*x) || x.is_ascii_digit()) {
                        j += 1;
                    }
                }
                if c.get(j) == Some(&'$') {
                    let tag: Vec<char> = c[i..=j].to_vec();
                    i = j + 1;
                    while i < c.len() {
                        if c[i..].starts_with(&tag) {
                            i += tag.len();
                            break;
                        }
                        line += usize::from(c[i] == '\n');
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
            '(' => {
                depth += 1;
                i += 1;
            }
            ')' => {
                depth = (depth - 1).max(0);
                i += 1;
            }
            ';' if depth == 0 => {
                out.push((c[start..=i].iter().collect(), line));
                start = i + 1;
                i += 1;
            }
            _ => {
                word = ident_cont(ch) && (was_word || ident_start(ch));
                i += 1;
            }
        }
    }
    let rest: String = c[start.min(c.len())..].iter().collect();
    if rest.lines().any(|l| !py::strip(l).is_empty() && !py::strip(l).starts_with("--")) {
        let end = script.matches('\n').count() + usize::from(!script.ends_with('\n') && !script.is_empty());
        out.push((rest, end.max(1)));
    }
    out
}

/// 연결을 돌리며 NOTICE 를 모은다.
struct Drive {
    conn: Connection<Socket, NoTlsStream>,
    notices: Arc<Mutex<Vec<DbError>>>,
}

impl Future for Drive {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let me = self.get_mut();
        loop {
            match me.conn.poll_message(cx) {
                Poll::Ready(Some(Ok(AsyncMessage::Notice(n)))) => {
                    if let Ok(mut all) = me.notices.lock() {
                        all.push(n);
                    }
                }
                Poll::Ready(Some(Ok(_))) => {}
                Poll::Ready(Some(Err(_)) | None) => return Poll::Ready(()),
                Poll::Pending => return Poll::Pending,
            }
        }
    }
}

/// psql 이 찍은 한 건. `head` 는 첫 줄, `text` 는 `kb_reject:` 를 찾는 글이다.
struct Said {
    head: String,
    text: String,
    gone: bool,
}

fn said(db: &DbError, line: usize) -> Said {
    let internal = match db.position() {
        Some(ErrorPosition::Internal { query, .. }) => Some(query.as_str()),
        _ => None,
    };
    let head = format!("psql:<stdin>:{line}: {}:  {}: {}", db.severity(), db.code().code(), db.message());
    let parts = [Some(head.as_str()), db.detail(), db.hint(), internal, db.where_()];
    let gone = db.code().code() == "23503" && db.message().starts_with("insert or update on table ") && db.message().contains("_id_fkey\"");
    Said { text: parts.into_iter().flatten().collect::<Vec<_>>().join("\n"), head, gone }
}

/// `kb_reject:([a-z_]+)` 의 첫 자리.
fn reject_code(text: &str) -> Option<String> {
    text.match_indices("kb_reject:").find_map(|(i, mark)| {
        let tail = &text[i + mark.len()..];
        let end = tail.find(|c: char| !(c.is_ascii_lowercase() || c == '_')).unwrap_or(tail.len());
        (end > 0).then(|| tail[..end].to_owned())
    })
}

/// `common.Pg.run` 의 실패 고르기. 잡은 글 전체에서 `kb_reject:` 를, 그다음 외래키를, 아니면 첫 줄 200자.
fn judge(all: &[Said]) -> Fail {
    let text = all.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("\n");
    if let Some(code) = reject_code(&text) {
        return Fail::Reject(code);
    }
    if all.iter().any(|s| s.gone) {
        return Fail::Reject("not_found".to_owned());
    }
    let heads = all.iter().map(|s| s.head.as_str()).collect::<Vec<_>>().join("\n");
    let first = py::splitlines(py::strip(&heads), false).first().map_or("(빈 오류)".to_owned(), |l| (*l).to_owned());
    Fail::Error(first.chars().take(200).collect())
}

pub struct Pg {
    config: Config,
    host: String,
    port: String,
}

fn key_error(k: &str) -> PyErr {
    PyErr::new("KeyError", py::repr(&Value::str(k)))
}

impl Pg {
    /// `Pg(cfg, dbname)`. 설정 칸이 없으면 KeyError, 비밀번호 파일을 못 읽으면 OSError 다.
    pub fn new(raw: &toml::Table, dbname: Option<&str>) -> Result<Pg, PyErr> {
        let db = raw.get("db").ok_or_else(|| key_error("db"))?;
        let field = |k: &str| -> Result<String, PyErr> {
            match db.get(k) {
                Some(toml::Value::String(s)) => Ok(s.clone()),
                Some(toml::Value::Integer(n)) => Ok(n.to_string()),
                Some(_) => Err(PyErr::new("TypeError", format!("db.{k}"))),
                None => Err(key_error(k)),
            }
        };
        field("pg_bin")?;
        let (host, port, user) = (field("host")?, field("port")?, field("user")?);
        let name = match dbname {
            Some(n) => n.to_owned(),
            None => field("name")?,
        };
        let path = engram_core::expand(&field("password_file")?);
        let bytes = std::fs::read(&path).map_err(|e| PyErr::os(&e, &path))?;
        let password = String::from_utf8(bytes).map_err(|_| PyErr::new("UnicodeDecodeError", "'utf-8' codec can't decode"))?;
        let mut config = Config::new();
        config
            .host(&host)
            .port(port.parse().map_err(|_| PyErr::new("ValueError", format!("port {port}")))?)
            .user(&user)
            .password(py::strip(&password))
            .dbname(&name)
            .application_name("engram")
            .connect_timeout(CONNECT);
        Ok(Pg { config, host, port })
    }

    /// `psql: error: connection to server at "H", port P failed: …`.
    fn connect_text(&self, e: &tokio_postgres::Error) -> String {
        let why = match e.as_db_error() {
            Some(db) => format!("{}:  {}", db.severity(), db.message()),
            None => {
                let mut at: Option<&(dyn std::error::Error + 'static)> = Some(e);
                let mut why = e.to_string();
                while let Some(err) = at {
                    if let Some(io) = err.downcast_ref::<std::io::Error>() {
                        why = match (io.kind(), io.raw_os_error()) {
                            (std::io::ErrorKind::TimedOut, _) => "timeout expired".to_owned(),
                            (_, Some(n)) => engram_core::pyos::strerror(n),
                            _ => io.to_string(),
                        };
                        break;
                    }
                    at = err.source();
                }
                why
            }
        };
        format!("psql: error: connection to server at \"{}\", port {} failed: {why}", self.host, self.port)
    }

    async fn exec(&self, script: &str) -> Result<String, Fail> {
        let (client, conn) =
            self.config.connect(NoTls).await.map_err(|e| Fail::Error(self.connect_text(&e).chars().take(200).collect()))?;
        let notices = Arc::new(Mutex::new(Vec::new()));
        tokio::spawn(Drive { conn, notices: notices.clone() });
        let mut out = String::new();
        let mut heard: Vec<Said> = Vec::new();
        for (stmt, line) in statements(script) {
            let got = client.simple_query(&stmt).await;
            if let Ok(mut all) = notices.lock() {
                heard.extend(all.drain(..).map(|n| said(&n, line)));
            }
            match got {
                Ok(messages) => {
                    for m in &messages {
                        if let SimpleQueryMessage::Row(row) = m {
                            for i in 0..row.len() {
                                if i > 0 {
                                    out.push('|');
                                }
                                out.push_str(row.try_get(i).ok().flatten().unwrap_or(""));
                            }
                            out.push('\n');
                        }
                    }
                }
                Err(e) => {
                    match e.as_db_error() {
                        Some(db) => heard.push(said(db, line)),
                        None => heard.push(Said { head: format!("psql:<stdin>:{line}: {e}"), text: String::new(), gone: false }),
                    }
                    return Err(judge(&heard));
                }
            }
        }
        Ok(out)
    }

    /// 스크립트 하나를 연결 하나에서 돌리고 `psql -At` 의 표준 출력을 돌려준다.
    pub fn run(&self, script: &str) -> Result<String, Fail> {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| Fail::Error(e.to_string()))?;
        rt.block_on(async { tokio::time::timeout(EXECUTE, self.exec(script)).await.unwrap_or(Err(Fail::Timeout)) })
    }

    /// select 하나를 JSON 값 하나로 받는다.
    pub fn json(&self, select_sql: &str) -> Result<Value, Fail> {
        let out = self.run(&format!("select coalesce(jsonb_agg(t), '[]')::text from ({select_sql}) t;\n"))?;
        match py::strip(&out) {
            "" => Ok(Value::List(Vec::new())),
            text => json::loads(text).map_err(|_| Fail::NotJson),
        }
    }

    /// 마지막 줄.
    pub fn scalar(&self, sql: &str) -> Result<String, Fail> {
        let trimmed = py::strip_end(sql).trim_end_matches(';');
        let out = self.run(&format!("{trimmed};\n"))?;
        let out = out.trim_end_matches('\n');
        Ok(out.rsplit_once('\n').map_or(out, |x| x.1).to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<usize> {
        statements(s).into_iter().map(|x| x.1).collect()
    }

    #[test]
    fn splits_like_psql() {
        assert_eq!(lines("begin;\nselect 1;\n\nselect from where;\ncommit;\n"), vec![1, 2, 4, 5]);
        assert_eq!(
            statements("create table p_f (x text default (';'));\nselect ('a;b' ||\n 'c'; \nx;\ncommit;\n").last().map(|x| x.1),
            Some(5)
        );
        assert_eq!(lines("-- 주석; 안\n/* 덩어리; /* 겹 */ 주석 */ select 1;\nselect 2;\n"), vec![2, 3]);
        assert_eq!(lines("select E'a\\';b';\nselect 1;\n"), vec![1, 2]);
        assert_eq!(lines("select 'a'';b';\nselect 1;\n"), vec![1, 2]);
        assert_eq!(lines("select $a$ ; $b$ ;\n $a$;\nselect 1;\n"), vec![2, 3]);
        assert_eq!(lines("create function f() returns int language plpgsql as $f$\nbegin\n  return 1;\nend $f$;\n"), vec![4]);
        assert_eq!(lines("create table \"p;g\" (x int);\nselect x$y from t;\n"), vec![1, 2]);
        assert_eq!(lines("select a$b$ from t; select 1;\n"), vec![1, 1]);
        assert_eq!(lines("select 1;\n-- 끝 주석\n\n"), vec![1]);
        assert_eq!(lines("select 1"), vec![1]);
    }

    #[test]
    fn rejects_and_first_lines() {
        assert_eq!(reject_code("x kb_reject:read_only y"), Some("read_only".into()));
        let s = |head: &str, gone| Said { head: head.into(), text: head.into(), gone };
        assert_eq!(
            judge(&[s("psql:<stdin>:5: NOTICE:  00000: a", false), s("psql:<stdin>:6: ERROR:  22012: b", false)]),
            Fail::Error("psql:<stdin>:5: NOTICE:  00000: a".into())
        );
        assert_eq!(judge(&[s("psql:<stdin>:6: ERROR:  P0001: 첫\n둘", false)]), Fail::Error("psql:<stdin>:6: ERROR:  P0001: 첫".into()));
        assert_eq!(judge(&[s("x", true)]), Fail::Reject("not_found".into()));
        assert_eq!(judge(&[s("가".repeat(300).as_str(), false)]), Fail::Error("가".repeat(200)));
    }
}
