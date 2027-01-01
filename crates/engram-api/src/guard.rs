//! 쓰기가 DB 에 가기 전에 지나는 곳. 검사 순서가 곧 어떤 거절이 먼저 나는지다. 보안 경계라 혼자 고치지 않는다.
//!
//! 정본 호스트 → 비밀값 → actor → (지우는 경로면) 소유자 순서다. 앞의 둘은 `http::serve` 가 모든 쓰기에 한 번 보고,
//! 뒤의 둘은 처리기가 `writer`·`owner` 로 본다. DB 문지기 `kb.assert_writable` 는 그 뒤에 따로 본다.

use std::collections::HashSet;
use std::sync::LazyLock;

use axum::http::HeaderMap;
use axum::http::header::{HOST, ORIGIN};
use engram_core::json::{Value, dumps};
use engram_core::pg::lit_str;
use engram_core::session_ok;
use engram_core::url::refuse_reason;
use regex::Regex;

use crate::App;
use crate::fail::{D, Fail, Q, reject};

/// 머리글은 latin-1 로 읽는다.
fn latin1(raw: &[u8]) -> String {
    raw.iter().map(|&b| b as char).collect()
}

/// 경로를 보기 전에 다른 사이트에서 온 브라우저 요청을 막는다. Origin 이 있으면 이름과 상관없이 거부다.
pub fn refuse(headers: &HeaderMap, allowed: &HashSet<String>) -> Option<&'static str> {
    if headers.contains_key(ORIGIN) {
        return Some("bad_origin");
    }
    // 다른 사이트의 `<img>`·`<script>` 가 보내는 GET 에는 Origin 이 없다. 브라우저는 그 요청에 Sec-Fetch-Site 를 붙이고
    // 페이지의 스크립트는 이 머리를 못 바꾼다. CLI 와 화면 서버는 이 머리를 보내지 않는다. 주소창에 직접 친 것(none)은 둔다
    if headers.get("sec-fetch-site").is_some_and(|v| !matches!(v.as_bytes(), b"none" | b"same-origin")) {
        return Some("bad_origin");
    }
    refuse_reason(headers.get(HOST).map(|h| latin1(h.as_bytes())).as_deref(), None, allowed)
}

const fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

const fn upper(b: u8) -> bool {
    b.is_ascii_uppercase() || b.is_ascii_digit()
}

/// `(?<![A-Za-z0-9_-])sk-[A-Za-z0-9_-]{20,}`. Rust regex 에 뒤를 보는 표현이 없다.
fn api_key(s: &str) -> bool {
    let b = s.as_bytes();
    (0..b.len()).any(|i| {
        b[i..].starts_with(b"sk-") && (i == 0 || !word(b[i - 1])) && b[i + 3..].iter().take(20).filter(|&&c| word(c)).count() == 20
    })
}

/// `(?<![A-Z0-9])(AKIA|ASIA)[A-Z0-9]{16}(?![A-Z0-9])`.
fn aws_key(s: &str) -> bool {
    let b = s.as_bytes();
    (0..b.len()).any(|i| {
        (b[i..].starts_with(b"AKIA") || b[i..].starts_with(b"ASIA"))
            && (i == 0 || !upper(b[i - 1]))
            && b.len() >= i + 20
            && b[i + 4..i + 20].iter().all(|&c| upper(c))
            && b.get(i + 20).is_none_or(|&c| !upper(c))
    })
}

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("고정된 정규식이다")
}

static PRIVATE_KEY: LazyLock<Regex> = LazyLock::new(|| rx(r"-----BEGIN [A-Z ]*PRIVATE KEY-----"));
static GITHUB: LazyLock<Regex> = LazyLock::new(|| rx(r"gh[pousr]_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{40,}"));
static SLACK: LazyLock<Regex> = LazyLock::new(|| rx(r"xox[abposr]-[A-Za-z0-9-]{10,}"));
// 봇 토큰(`token`). 본문에 섞이면 기록에 남으니 받지 않는다
static ENGRAM_TOKEN: LazyLock<Regex> = LazyLock::new(|| rx(r"egt_[0-9a-f]{64}"));
// 공백으로 `\x1c`~`\x1f` 도 받는다
static PASSWORD: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)(password|passwd|pwd)[\s\x1c-\x1f]*=[\s\x1c-\x1f]*[^\s\x1c-\x1f]"));

/// 비밀값 규칙에 걸리면 그 규칙 이름. 요청 본문 밖의 글(받은 줄)을 볼 때도 쓴다(`share_accept`).
pub fn secret_rule(s: &str) -> Option<&'static str> {
    if PRIVATE_KEY.is_match(s) {
        Some("private_key")
    } else if GITHUB.is_match(s) {
        Some("github_token")
    } else if api_key(s) {
        Some("api_key")
    } else if aws_key(s) {
        Some("aws_access_key")
    } else if SLACK.is_match(s) {
        Some("slack_token")
    } else if ENGRAM_TOKEN.is_match(s) {
        Some("engram_token")
    } else if PASSWORD.is_match(s) {
        Some("password")
    } else {
        None
    }
}

/// `strings(v)` 를 차례대로 훑어 처음 나온 답을 돌려준다. 사전은 키 다음 값이다.
fn first_in<T>(v: &Value, f: &impl Fn(&str) -> Option<T>) -> Option<T> {
    match v {
        Value::Str(s) => f(s),
        Value::Dict(m) => m.iter().find_map(|(k, x)| f(k).or_else(|| first_in(x, f))),
        Value::List(items) => items.iter().find_map(|x| first_in(x, f)),
        _ => None,
    }
}

fn first_in_dict<T>(d: &D, f: &impl Fn(&str) -> Option<T>) -> Option<T> {
    d.iter().find_map(|(k, x)| f(k).or_else(|| first_in(x, f)))
}

pub fn refuse_secret(d: &D) -> Result<(), Fail> {
    first_in_dict(d, &secret_rule).map_or(Ok(()), |rule| Err(Fail::Secret(rule)))
}

const NUL: &str = "글자 \\u0000 은 받지 않음";

/// Postgres text 는 NUL 을 담지 못한다.
pub fn no_nul(d: &D) -> Result<(), Fail> {
    let hit = first_in_dict(d, &|s: &str| s.contains('\0').then_some(()));
    hit.map_or(Ok(()), |()| Err(Fail::Bad(NUL.into())))
}

pub fn no_nul_query(q: &Q) -> Result<(), Fail> {
    let nul = |s: &String| s.contains('\0');
    if q.iter().any(|(k, values)| nul(k) || values.iter().any(nul)) { Err(Fail::Bad(NUL.into())) } else { Ok(()) }
}

impl App {
    pub fn gate(&self) -> Result<(), Fail> {
        if self.me == self.primary_host { Ok(()) } else { Err(reject("host_mismatch")) }
    }

    pub fn actor<'a>(&self, d: &'a D) -> Result<&'a str, Fail> {
        match d.get("actor") {
            Some(Value::Str(a)) if self.listed_actor(a) => Ok(a),
            _ => Err(reject("unknown_actor")),
        }
    }

    pub fn listed_actor(&self, a: &str) -> bool {
        let actors = self.raw.get("engram_actors").and_then(toml::Value::as_array);
        actors.is_some_and(|list| list.iter().any(|x| x.as_str() == Some(a)))
    }

    /// 읽기의 actor 거르개. 지난 기록의 영문 이름표는 설정에서 빠졌어도 읽고, `grokbot(개발봇)` 같은 별칭은 설정에 있을 때만 받는다.
    pub fn readable_actor(&self, a: &str) -> bool {
        session_ok(a) || self.listed_actor(a)
    }

    /// 쓰기 SQL 의 앞 인자: 내 호스트, epoch, actor. 정본 호스트와 비밀값은 `http::serve` 가 이미 봤다.
    pub fn writer(&self, d: &D) -> Result<String, Fail> {
        Ok(format!("{}, {}, {}", lit_str(&self.me), self.epoch, lit_str(self.actor(d)?)))
    }

    pub fn owner_actor(&self) -> Option<&str> {
        self.raw.get("owner_actor").and_then(toml::Value::as_str)
    }

    /// 바깥에서 오는 이름표인가: 설정 `[mcp] actor`(인터넷 MCP 문), `[mcp.apps.<이름>] actor`(같은 문에 붙는 다른 앱, 꺼 둔 앱도),
    /// `[inbox] actor`(드라이브 우편함).
    /// 이 이름표의 작업판 쓰기는 remote 읽기처럼 가린 프로젝트와 가린 일(`core.area_hidden`)을 없는 것으로 다룬다(`work.rs`).
    pub fn outside_actor(&self, a: &str) -> bool {
        let named = |t: &toml::Value| t.get("actor").and_then(toml::Value::as_str) == Some(a);
        let apps = self.raw.get("mcp").and_then(|m| m.get("apps")).and_then(toml::Value::as_table);
        ["mcp", "inbox"].into_iter().any(|s| self.raw.get(s).is_some_and(named)) || apps.is_some_and(|t| t.values().any(named))
    }

    /// 지우는 경로는 모두 DB 에 가기 전에 여기를 지난다. 설정에 소유자가 없으면 아무도 못 한다.
    pub fn owner(&self, d: &D) -> Result<String, Fail> {
        let w = self.writer(d)?;
        match self.owner_actor() {
            Some(name) if !name.is_empty() && self.actor(d)? == name => Ok(w),
            _ => Err(reject("not_owner")),
        }
    }

    /// 장부를 맡은 봇(ledger_owner 범위)도 하는 장부 쓰기. 범위는 `http::serve` 가 이미 봤다: 토큰 없이는 오지 못하고
    /// (`module::needs_token`), 토큰은 ledger_owner 나 owner 를 품어야 한다. 본문의 actor 는 토큰의 이름표다(`token::stamp`).
    /// 그래서 여기서는 소유자가 정해져 있는지만 본다. 설정에 소유자가 없으면 아무도 못 한다(`owner` 와 같다).
    pub fn keeper(&self, d: &D) -> Result<String, Fail> {
        match self.owner_actor() {
            Some(name) if !name.is_empty() => self.writer(d),
            _ => Err(reject("not_owner")),
        }
    }

    /// 쓰기 본문의 `via`. 없으면 빈 글(트리거가 direct). 있으면 같은 트랜잭션의 `set_config`.
    pub fn via_prefix(&self, actor: &str, d: &D) -> Result<String, Fail> {
        let require = require_via(&self.raw).map_err(crate::fail::bad)?;
        Ok(read_via(|name| self.listed_actor(name), actor, require, d.get("via"))?.sql())
    }
}

/// 없거나 false 면 끈다. 칸이 있는데 참·거짓이 아니면 띄우지 않는다.
pub fn require_via(raw: &toml::Table) -> Result<bool, &'static str> {
    match raw.get("engram_require_via") {
        None => Ok(false),
        Some(toml::Value::Boolean(on)) => Ok(*on),
        Some(_) => Err("설정 engram_require_via 는 true 또는 false"),
    }
}

pub enum Via {
    Direct,
    Gateway { agent_id: String, id_source: &'static str, on_behalf_of: Option<String> },
}

impl Via {
    fn sql(&self) -> String {
        let Some(json) = self.setting() else { return String::new() };
        format!("select set_config('engram.via', {}, true);\n", lit_str(&json))
    }

    fn setting(&self) -> Option<String> {
        let Via::Gateway { agent_id, id_source, on_behalf_of } = self else { return None };
        let mut body = D::new();
        body.insert("agent_id".to_owned(), Value::str(agent_id));
        body.insert("id_source".to_owned(), Value::str(*id_source));
        if let Some(who) = on_behalf_of {
            body.insert("on_behalf_of".to_owned(), Value::str(who));
        }
        Some(dumps(&Value::Dict(body), false, false))
    }
}

fn uuid_ok(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    for (i, &c) in b.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if c != b'-' {
                return false;
            }
        } else if !c.is_ascii_digit() && !(b'a'..=b'f').contains(&c) {
            return false;
        }
    }
    true
}

/// `grokbot(이름)`. 빈 속과 괄호가 더 있는 이름은 아니다.
fn grokbot_alias(s: &str) -> bool {
    let Some(inner) = s.strip_prefix("grokbot(").and_then(|rest| rest.strip_suffix(')')) else { return false };
    let n = inner.chars().count();
    (1..=32).contains(&n) && inner.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn field<'a>(m: &'a D, k: &str) -> Result<Option<&'a str>, Fail> {
    match m.get(k) {
        None => Ok(None),
        Some(Value::Str(s)) => Ok(Some(s)),
        Some(_) => Err(reject("bad_via")),
    }
}

pub fn read_via(listed: impl Fn(&str) -> bool, actor: &str, require: bool, via: Option<&Value>) -> Result<Via, Fail> {
    let Some(via) = via else {
        return if require && grokbot_alias(actor) { Err(reject("via_required")) } else { Ok(Via::Direct) };
    };
    let Value::Dict(m) = via else { return Err(reject("bad_via")) };
    let Some(agent_id) = field(m, "agent_id")? else { return Err(reject("bad_via")) };
    if !uuid_ok(agent_id) {
        return Err(reject("bad_via"));
    }
    let id_source = match field(m, "id_source")? {
        Some("env") => "env",
        Some("declared") => "declared",
        _ => return Err(reject("bad_via")),
    };
    if !matches!(field(m, "gateway")?, None | Some("engram-gw")) {
        return Err(reject("bad_via"));
    }
    let on_behalf_of = match field(m, "on_behalf_of")? {
        None => None,
        Some(who) if !who.is_empty() && who != actor && listed(who) => Some(who.to_owned()),
        Some(_) => return Err(reject("bad_via")),
    };
    Ok(Via::Gateway { agent_id: agent_id.to_owned(), id_source, on_behalf_of })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(s: &str) -> Option<&'static str> {
        secret_rule(s)
    }

    #[test]
    fn secret_rules_match_the_python_patterns() {
        let g = "ghp_".to_owned() + &"a".repeat(36);
        for (s, want) in [
            (concat!("-----BEGIN ", "RSA PRIVATE KEY-----"), Some("private_key")),
            (concat!("-----BEGIN ", "PRIVATE KEY-----"), Some("private_key")),
            (concat!("-----BEGIN ", "rsa PRIVATE KEY-----"), None),
            (g.as_str(), Some("github_token")),
            ("ghp_short", None),
            (&format!("github_pat_{}", "a_".repeat(20)), Some("github_token")),
            (&format!("sk-{}", "a".repeat(20)), Some("api_key")),
            (&format!("sk-{}", "a".repeat(19)), None),
            (&format!("task-{}", "a".repeat(30)), None),
            (&format!("가sk-{}", "a".repeat(20)), Some("api_key")),
            (&format!("xsk-sk-{}", "a".repeat(20)), None),
            (&format!("sk-{}가", "-".repeat(20)), Some("api_key")),
            (concat!("AK", "IAABCDEFGHIJKLMNOP"), Some("aws_access_key")),
            (concat!("AS", "IAABCDEFGHIJKLMNOP"), Some("aws_access_key")),
            (concat!("XAK", "IAABCDEFGHIJKLMNOP"), None),
            (concat!("AK", "IAABCDEFGHIJKLMNOPQ"), None),
            (concat!("AK", "IAABCDEFGHIJKLMNO"), None),
            (concat!("AS", "IASIAABCDEFGHIJKLMNOP"), None),
            (concat!("AS", "IASIAABCDEFGHIJKLM"), Some("aws_access_key")),
            ("xoxb-1234567890", Some("slack_token")),
            (&format!("egt_{}", "0a".repeat(32)), Some("engram_token")),
            (&format!("egt_{}", "0a".repeat(31)), None),
            ("xoxb-123456789", None),
            ("password=x", Some("password")),
            ("PASSWD  =  y", Some("password")),
            ("pwd\u{1c}=\u{a0}z", Some("password")),
            ("paſſword=x", Some("password")),
            ("password =", None),
            ("password = \u{2003}", None),
            ("password", None),
            ("비밀번호 바꾸기, task-runner 정리, password 재설정", None),
        ] {
            assert_eq!(rule(s), want, "{s:?}");
        }
        assert_eq!(rule(&format!("password=x {g}")), Some("github_token"));
    }

    #[test]
    fn walks_keys_values_and_lists_in_order() {
        let d: D =
            [("a".to_owned(), Value::List(vec![Value::int(1), Value::Dict([("pwd=1".to_owned(), Value::Null)].into_iter().collect())]))]
                .into_iter()
                .collect();
        assert!(matches!(refuse_secret(&d), Err(Fail::Secret("password"))));
        let nul: D = [("a\0".to_owned(), Value::Null)].into_iter().collect();
        assert!(matches!(no_nul(&nul), Err(Fail::Bad(_))));
        let q: Q = [("a".to_owned(), vec!["x".to_owned(), "\0".to_owned()])].into_iter().collect();
        assert!(matches!(no_nul_query(&q), Err(Fail::Bad(_))));
    }

    #[test]
    fn origin_beats_host() {
        let allowed: HashSet<String> = ["127.0.0.1".to_owned()].into();
        let mut h = HeaderMap::new();
        assert_eq!(refuse(&h, &allowed), None);
        h.insert(HOST, "127.0.0.1:8765".parse().unwrap());
        assert_eq!(refuse(&h, &allowed), None);
        h.insert(HOST, "evil".parse().unwrap());
        assert_eq!(refuse(&h, &allowed), Some("bad_host"));
        h.insert(ORIGIN, "http://127.0.0.1".parse().unwrap());
        assert_eq!(refuse(&h, &allowed), Some("bad_origin"));
    }

    #[test]
    fn other_sites_cannot_read_without_origin() {
        let allowed: HashSet<String> = ["127.0.0.1".to_owned()].into();
        let got = ["none", "same-origin", "cross-site", "same-site", ""].map(|site| {
            let mut h = HeaderMap::new();
            h.insert(HOST, "127.0.0.1:8765".parse().unwrap());
            h.insert("sec-fetch-site", site.parse().unwrap());
            refuse(&h, &allowed)
        });
        assert_eq!(got, [None, None, Some("bad_origin"), Some("bad_origin"), Some("bad_origin")]);
    }

    #[test]
    fn via_boundary() {
        let mut c = engram_testkit::Checks::new("via");
        const ID: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        let names = ["mybot", "user", "grokbot", "grokbot(개발봇)"];
        let listed = |a: &str| names.contains(&a);
        let reason = |r: Result<Via, Fail>| match r {
            Ok(Via::Direct) => "direct".to_owned(),
            Ok(Via::Gateway { .. }) => "gateway".to_owned(),
            Err(Fail::Reject(code, _)) => code,
            Err(other) => format!("{other:?}"),
        };
        c.check("열쇠가 없으면 direct", reason(read_via(listed, "mybot", false, None)) == "direct");
        c.check("require 가 꺼지면 없는 via 도 direct", reason(read_via(listed, "grokbot(개발봇)", false, None)) == "direct");
        c.check("보통 grokbot 은 require 가 켜져도 direct", reason(read_via(listed, "grokbot", true, None)) == "direct");
        c.check("빈 괄호는 별칭이 아니라 direct", reason(read_via(listed, "grokbot()", true, None)) == "direct");
        c.check(
            "require 와 grokbot(이름) 은 via 가 없으면 via_required",
            reason(read_via(listed, "grokbot(개발봇)", true, None)) == "via_required",
        );
        c.check("direct 는 SQL 앞머리가 없다", read_via(listed, "mybot", false, None).unwrap().sql().is_empty());
        c.check("bad_via 와 via_required 는 400", crate::fail::status("bad_via") == 400 && crate::fail::status("via_required") == 400);

        let good = Value::dict([
            ("gateway", Value::str("engram-gw")),
            ("agent_id", Value::str(ID)),
            ("id_source", Value::str("env")),
            ("on_behalf_of", Value::str("user")),
            ("extra", Value::int(1)),
        ]);
        let via = read_via(listed, "mybot", true, Some(&good)).unwrap();
        let Via::Gateway { agent_id, id_source, on_behalf_of } = &via else { panic!("gateway") };
        let json = via.setting().unwrap();
        let Value::Dict(m) = engram_core::json::loads(&json).unwrap() else { panic!("json") };
        let sql = via.sql();
        let want = format!(r#"{{"agent_id": "{ID}", "id_source": "env", "on_behalf_of": "user"}}"#);
        c.check_d(
            "올바른 객체는 gateway JSON 이고 세션 값에만 들어간다",
            agent_id == ID
                && *id_source == "env"
                && on_behalf_of.as_deref() == Some("user")
                && json == want
                && m.get("gateway").is_none()
                && m.get("extra").is_none()
                && sql == format!("select set_config('engram.via', {}, true);\n", lit_str(&json))
                && !sql.contains(ID),
            &sql,
        );

        let bad = |v: Value| reason(read_via(listed, "mybot", true, Some(&v)));
        c.check("null 은 bad_via", bad(Value::Null) == "bad_via");
        c.check("글자는 bad_via", bad(Value::str("gateway")) == "bad_via");
        c.check("목록은 bad_via", bad(Value::List(vec![])) == "bad_via");
        c.check("숫자는 bad_via", bad(Value::int(1)) == "bad_via");
        c.check("참거짓은 bad_via", bad(Value::Bool(false)) == "bad_via");
        c.check("null 은 require 를 피하지 못한다", reason(read_via(listed, "grokbot(개발봇)", true, Some(&Value::Null))) == "bad_via");
        c.check("agent_id 가 없으면 bad_via", bad(Value::dict([("id_source", Value::str("env"))])) == "bad_via");
        c.check("id_source 가 없으면 bad_via", bad(Value::dict([("agent_id", Value::str(ID))])) == "bad_via");
        c.check(
            "대문자 uuid 는 bad_via",
            bad(Value::dict([("agent_id", Value::str("AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE")), ("id_source", Value::str("env"))]))
                == "bad_via",
        );
        c.check(
            "모르는 id_source 는 bad_via",
            bad(Value::dict([("agent_id", Value::str(ID)), ("id_source", Value::str("cookie"))])) == "bad_via",
        );
        c.check(
            "gateway 가 engram-gw 가 아니면 bad_via",
            bad(Value::dict([("agent_id", Value::str(ID)), ("id_source", Value::str("env")), ("gateway", Value::str("other"))]))
                == "bad_via",
        );
        c.check(
            "목록에 없는 on_behalf_of 는 bad_via",
            bad(Value::dict([("agent_id", Value::str(ID)), ("id_source", Value::str("env")), ("on_behalf_of", Value::str("stranger"))]))
                == "bad_via",
        );
        c.check(
            "actor 와 같은 on_behalf_of 는 bad_via",
            bad(Value::dict([("agent_id", Value::str(ID)), ("id_source", Value::str("env")), ("on_behalf_of", Value::str("mybot"))]))
                == "bad_via",
        );
        c.check(
            "빈 on_behalf_of 는 bad_via",
            bad(Value::dict([("agent_id", Value::str(ID)), ("id_source", Value::str("env")), ("on_behalf_of", Value::str(""))]))
                == "bad_via",
        );
        c.check(
            "on_behalf_of 가 없어도 gateway",
            bad(Value::dict([("agent_id", Value::str(ID)), ("id_source", Value::str("declared"))])) == "gateway",
        );

        let mut raw = toml::Table::new();
        c.check("설정 열쇠가 없으면 꺼짐", require_via(&raw) == Ok(false));
        raw.insert("engram_require_via".into(), toml::Value::Boolean(false));
        c.check("false 면 꺼짐", require_via(&raw) == Ok(false));
        raw.insert("engram_require_via".into(), toml::Value::Boolean(true));
        c.check("true 면 켜짐", require_via(&raw) == Ok(true));
        raw.insert("engram_require_via".into(), toml::Value::String("true".into()));
        c.check("글자 오타는 띄우기를 실패시킨다", require_via(&raw).is_err());
        raw.insert("engram_require_via".into(), toml::Value::Integer(1));
        c.check("숫자 오타는 띄우기를 실패시킨다", require_via(&raw).is_err());
    }
}
