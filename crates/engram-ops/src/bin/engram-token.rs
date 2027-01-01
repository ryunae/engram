//! 봇 토큰 만들기·목록·끊기(마이그레이션 077, `auth.*` 함수). API 를 거치지 않고 맥에서 DB 에 바로 쓴다.
//!
//!   engram-token --config C --new claude-code --scope read,work [--days 30] [--note 글] [--out 파일]
//!   engram-token --config C --list
//!   engram-token --config C --revoke 3
//!
//! 원문은 만들 때 한 번만 내고(`--out` 이면 권한 600 새 파일에만) DB 에는 sha256 만 남는다.
//! actor 는 설정 `engram_actors` 에 있어야 한다. owner 범위는 `owner_actor` 의 토큰에만, 그 토큰에는 꼭 준다.

use std::io::{Read, Write};
use std::process::ExitCode;

use engram_cli::args::{Arg, Parser};
use engram_core::json::{self, Value};
use engram_core::module::SCOPES;
use engram_core::pg::lit_str;
use engram_ops::pg::{Fail, Pg};
use engram_ops::{err, out, pure_path};
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `egt_` + 운영체제 난수 32바이트의 16진수.
fn fresh() -> Result<String, String> {
    let mut buf = [0u8; 32];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf)).map_err(|e| format!("난수를 못 읽음: {e}"))?;
    Ok(format!("egt_{}", hex(&buf)))
}

fn listed(raw: &toml::Table, key: &str, name: &str) -> bool {
    match raw.get(key) {
        Some(toml::Value::Array(list)) => list.iter().any(|x| x.as_str() == Some(name)),
        Some(toml::Value::String(s)) => s == name,
        _ => false,
    }
}

fn scopes(arg: &str) -> Result<Vec<String>, String> {
    let mut got: Vec<String> = arg.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
    got.sort();
    got.dedup();
    if got.is_empty() || got.iter().any(|s| !SCOPES.contains(&s.as_str())) {
        return Err(format!("--scope 는 {} 중 쉼표로", SCOPES.join(",")));
    }
    // remote, rondo, pm 은 걸러진 좁은 길만 여는 범위다. 다른 범위와 섞으면 거르지 않은 길이 같이 열린다
    for alone in ["remote", "rondo", "pm"] {
        if got.len() > 1 && got.iter().any(|s| s == alone) {
            return Err(format!("--scope {alone} 는 혼자만"));
        }
    }
    Ok(got)
}

fn fail(e: Fail) -> String {
    match e {
        Fail::Reject(m) | Fail::Error(m) => m,
        other => other.to_string(),
    }
}

fn run() -> Result<u8, String> {
    let p = Parser {
        prog: "engram-token".to_owned(),
        about: "",
        args: vec![
            engram_ops::help_arg(),
            Arg::opt("--config").req(),
            Arg::opt("--db").help("설정의 db.name 대신 쓸 DB(시험용)"),
            Arg::opt("--new").help("이 actor 의 토큰을 만든다"),
            Arg::opt("--scope").help("read,work,write,owner 등에서 쉼표로(--new 와). remote, rondo, pm 은 혼자만"),
            Arg::opt("--days").help("살아 있는 날 수, 1~366(기본 30)"),
            Arg::opt("--note").help("어디에 쓰는 토큰인지 한 줄"),
            Arg::opt("--out").help("원문을 이 새 파일에 쓴다(권한 600). 없으면 화면에 낸다"),
            Arg::flag("--list").help("토큰 목록(해시는 내지 않음)"),
            Arg::opt("--revoke").help("이 id 의 토큰을 끊는다"),
        ],
        sub: None,
    };
    let a = match engram_ops::parse(&p, &engram_ops::args()) {
        Ok(a) => a,
        Err(code) => return Ok(code as u8),
    };
    let raw = engram_core::config::load_config(a.str("config").unwrap_or(""))?;
    let pg = Pg::new(&raw, a.str("db")).map_err(|e| e.to_string())?;
    if a.on("list") {
        let got = pg.scalar("select auth.token_list()").map_err(fail)?;
        let rows = json::loads(&got).map_err(|_| "목록이 JSON 이 아님".to_owned())?;
        if let Value::List(rows) = rows {
            for r in &rows {
                out(&json::dumps(r, false, false));
            }
        }
        return Ok(0);
    }
    if let Some(id) = a.str("revoke") {
        let Ok(id) = id.parse::<i64>() else { return Err("--revoke 는 번호".to_owned()) };
        let done = pg.scalar(&format!("select auth.token_revoke({id})")).map_err(fail)?;
        out(if done == "t" { "끊음" } else { "없거나 이미 끊김" });
        return Ok(if done == "t" { 0 } else { 1 });
    }
    let Some(actor) = a.str("new") else {
        out("--new, --list, --revoke 중 하나");
        return Ok(2);
    };
    if !listed(&raw, "engram_actors", actor) {
        out(&format!("멈춤: {actor} 는 설정 engram_actors 에 없다"));
        return Ok(2);
    }
    let scope = scopes(a.str("scope").unwrap_or(""))?;
    let days = a.str("days").unwrap_or("30").parse::<i64>().map_err(|_| "--days 는 번호".to_owned())?;
    let owner = match raw.get("owner_actor") {
        Some(toml::Value::String(s)) => s.as_str(),
        _ => "",
    };
    let token = fresh()?;
    let sha = hex(&Sha256::digest(token.as_bytes()));
    let arr = format!("array[{}]::text[]", scope.iter().map(|s| lit_str(s)).collect::<Vec<_>>().join(", "));
    let id = pg
        .scalar(&format!(
            "select auth.token_new({}, {arr}, {days}, {}, {}, {})",
            lit_str(actor),
            lit_str(a.str("note").unwrap_or("")),
            lit_str(&sha),
            lit_str(owner)
        ))
        .map_err(fail)?;
    match a.str("out") {
        Some(path) => {
            let path = pure_path(path);
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode600()
                .open(&path)
                .map_err(|e| format!("{path} 를 새로 못 만듦(이미 있으면 지우고 다시): {e}"))?;
            f.write_all(format!("{token}\n").as_bytes()).map_err(|e| e.to_string())?;
            out(&format!("만듦 id={id} actor={actor} scope={} days={days} → {path}", scope.join(",")));
        }
        None => {
            out(&format!("만듦 id={id} actor={actor} scope={} days={days}", scope.join(",")));
            out(&token);
        }
    }
    Ok(0)
}

trait Mode600 {
    fn mode600(&mut self) -> &mut Self;
}

impl Mode600 for std::fs::OpenOptions {
    fn mode600(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.mode(0o600)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            err(&format!("engram-token: {e}"));
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_words() {
        assert_eq!(scopes("work, read,read").unwrap(), ["read", "work"]);
        assert!(scopes("").is_err());
        assert!(scopes("read,admin").is_err());
        assert_eq!(scopes("work,meal,ledger_inbox").unwrap(), ["ledger_inbox", "meal", "work"]);
        assert_eq!(scopes("remote").unwrap(), ["remote"]);
        assert!(scopes("remote,read").is_err());
        assert_eq!(scopes("rondo").unwrap(), ["rondo"]);
        assert_eq!(scopes("pm").unwrap(), ["pm"]);
        assert!(scopes("read,pm").is_err() && scopes("rondo,pm").is_err());
        assert!(scopes("read,rondo").is_err() && scopes("rondo,remote").is_err());
    }

    #[test]
    fn fresh_tokens_differ() {
        let (a, b) = (fresh().unwrap(), fresh().unwrap());
        assert!(a.starts_with("egt_") && a.len() == 68 && a != b);
    }
}
