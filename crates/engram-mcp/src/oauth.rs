//! 바깥 문의 로그인(`[mcp.oauth]`). claude.ai 맞춤 커넥터가 쓰는 OAuth 2.1 의 좁은 판이다.
//!
//! - 손님 등록은 DCR(RFC 7591)만, 공개 손님(비밀 없음)만, 돌아갈 곳은 설정 목록(기본 claude.ai 하나)과 글자 그대로 같아야 한다.
//! - 허락 코드(authorization code)와 PKCE S256 만. 코드는 5분, 한 번만 쓴다.
//! - 접근 토큰(`ema_`)은 1시간이고 메모리에만 둔다(문을 다시 띄우면 손님이 갱신한다). 갱신 토큰(`emr_`)은 30일이고 쓸 때마다 바뀐다.
//!   바뀐 뒤 2분이 지난 옛 갱신 토큰이 오면 훔친 것으로 보고 그 허락을 통째로 끊는다.
//! - 저장 파일(`state_file`)에는 손님과 허락만 있고 토큰은 sha256 만 적는다. 0600 으로 쓰고 바꿔 끼운다.
//! - 허락 화면은 이 모듈이 그리지 않는다. 화면과 기기 확인은 `http.rs` 가 하고, 여기는 값 확인과 저장만 한다.
//! - 시각(초)은 부르는 쪽이 준다. 시험이 시계를 고른다.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use engram_core::json::{Value, dumps, loads};
use indexmap::IndexMap;
use sha2::{Digest, Sha256};

/// 접근 토큰의 수명(초).
pub const ACCESS_TTL: u64 = 3600;
/// 갱신 토큰의 수명(초). 갱신할 때마다 다시 센다.
pub const REFRESH_TTL: u64 = 30 * 86400;
const CODE_TTL: u64 = 300;
const ASK_TTL: u64 = 600;
/// 바뀐 옛 갱신 토큰을 봐주는 시간. 손님이 답을 못 받고 다시 보낸 경우다.
const REUSE_GRACE: u64 = 120;
const MAX_CLIENTS: usize = 20;
const MAX_GRANTS: usize = 10;
const MAX_ASKS: usize = 20;
const MAX_OLD: usize = 20;
/// 이 문이 내주는 범위 이름. 뜻은 도구 목록이 정한다.
pub const SCOPE: &str = "engram";
const SCOPES: [&str; 2] = [SCOPE, "offline_access"];
pub const ACCESS_PREFIX: &str = "ema_";
const REFRESH_PREFIX: &str = "emr_";
const CLIENT_PREFIX: &str = "emc_";

/// 설정 `[mcp.oauth]`.
pub struct Conf {
    /// 바깥 주소(`https://이름[:포트]`, 끝 `/` 없음). 발급자(issuer)이고, 그 뒤 `/mcp` 가 자원이다.
    pub public: String,
    /// 허락 화면 주소(tailnet 안, 브라우저가 여는 곳).
    pub authorize: String,
    /// 받는 돌아갈 곳(글자 그대로 비교).
    pub redirects: Vec<String>,
    pub state: PathBuf,
}

impl Conf {
    pub fn resource(&self) -> String {
        format!("{}/mcp", self.public)
    }

    pub fn resource_metadata_url(&self) -> String {
        format!("{}/.well-known/oauth-protected-resource", self.public)
    }

    /// RFC 9728 보호 자원 정보.
    pub fn protected(&self) -> Value {
        Value::dict([
            ("resource", Value::Str(self.resource())),
            ("authorization_servers", Value::List(vec![Value::Str(self.public.clone())])),
            ("scopes_supported", Value::List(vec![Value::str(SCOPE)])),
            ("bearer_methods_supported", Value::List(vec![Value::str("header")])),
        ])
    }

    /// RFC 8414 발급자 정보. CIMD 는 알리지 않는다(손님 문서를 받아 오지 않는다). Claude 는 그러면 DCR 로 등록한다.
    pub fn server(&self) -> Value {
        let list = |v: &[&str]| Value::List(v.iter().map(|s| Value::str(*s)).collect());
        Value::dict([
            ("issuer", Value::Str(self.public.clone())),
            ("authorization_endpoint", Value::Str(self.authorize.clone())),
            ("token_endpoint", Value::Str(format!("{}/oauth/token", self.public))),
            ("registration_endpoint", Value::Str(format!("{}/oauth/register", self.public))),
            ("response_types_supported", list(&["code"])),
            ("grant_types_supported", list(&["authorization_code", "refresh_token"])),
            ("code_challenge_methods_supported", list(&["S256"])),
            ("token_endpoint_auth_methods_supported", list(&["none"])),
            ("scopes_supported", list(&SCOPES)),
            ("authorization_response_iss_parameter_supported", Value::Bool(true)),
        ])
    }

    fn same_resource(&self, asked: &str) -> bool {
        asked.trim_end_matches('/') == self.resource()
    }
}

/// 토큰·등록 길의 거절. 글자는 RFC 6749·7591 의 `error` 값이다.
#[derive(Debug, PartialEq)]
pub struct Bad(pub &'static str);

/// 손님 하나(DCR 로 등록).
#[derive(Clone, Debug, PartialEq)]
struct Client {
    id: String,
    redirects: Vec<String>,
    created: u64,
    used: u64,
}

/// 허락 하나. 갱신 토큰이 바뀌어도 같은 허락이다.
#[derive(Clone, Debug, PartialEq)]
struct Grant {
    id: String,
    client: String,
    created: u64,
    /// 지금 갱신 토큰의 sha256 16진수.
    refresh: String,
    refresh_exp: u64,
    /// 바뀐 옛 갱신 토큰(sha256, 바뀐 시각).
    old: Vec<(String, u64)>,
}

struct Code {
    client: String,
    redirect: String,
    challenge: String,
    exp: u64,
}

/// 허락 화면이 기다리는 요청.
pub struct Ask {
    pub client: String,
    pub redirect: String,
    challenge: String,
    state: Option<String>,
    exp: u64,
}

pub struct Store {
    path: PathBuf,
    clients: IndexMap<String, Client>,
    grants: Vec<Grant>,
    /// 접근 토큰 sha256 → (허락 id, 끝 시각). 저장하지 않는다.
    access: HashMap<String, (String, u64)>,
    /// 허락 코드 sha256 → 코드.
    codes: HashMap<String, Code>,
    asks: IndexMap<String, Ask>,
}

fn sha(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// 난수 `n` 바이트의 16진수. 못 읽으면 None(부르는 쪽이 server_error).
fn random(n: usize) -> Option<String> {
    let mut b = vec![0u8; n];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).ok()?;
    Some(hex(&b))
}

fn num(v: Option<&Value>) -> Option<u64> {
    match v? {
        Value::Int(s) => s.parse().ok(),
        _ => None,
    }
}

fn text(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Str(s) => Some(s.clone()),
        _ => None,
    }
}

fn texts(v: Option<&Value>) -> Option<Vec<String>> {
    match v? {
        Value::List(l) => l.iter().map(|x| text(Some(x))).collect(),
        _ => None,
    }
}

/// 한 번만 온 칸. 두 번 오면 None(RFC 6749 3.1).
fn once<'a>(q: &'a IndexMap<String, Vec<String>>, k: &str) -> Result<Option<&'a str>, ()> {
    match q.get(k).map(Vec::as_slice) {
        None => Ok(None),
        Some([v]) => Ok(Some(v.as_str())),
        Some(_) => Err(()),
    }
}

/// PKCE 값의 글자(RFC 7636 4.1). 길이 43~128.
fn pkce_ok(s: &str) -> bool {
    (43..=128).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
}

/// `state` 는 손님이 정하는 글자다. 돌아갈 곳 주소에 실어 보내니 길이와 글자만 본다.
fn state_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 512 && s.bytes().all(|b| (0x21..0x7f).contains(&b))
}

fn s256(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn scope_ok(s: Option<&str>) -> bool {
    s.is_none_or(|s| s.split(' ').all(|w| SCOPES.contains(&w)))
}

/// 돌아갈 곳에 칸을 붙인다. 이미 `?` 가 있으면 `&` 로 잇는다.
fn with_query(base: &str, pairs: &[(&str, &str)]) -> String {
    let sep = if base.contains('?') { '&' } else { '?' };
    format!("{base}{sep}{}", engram_core::py::urlencode(pairs))
}

impl Store {
    /// 저장 파일을 읽는다. 없으면 빈 것이다. 틀린 파일이면 띄우지 않는다(지우고 다시 연결하면 된다).
    pub fn open(path: PathBuf) -> Result<Store, String> {
        let mut store = Store {
            path,
            clients: IndexMap::new(),
            grants: Vec::new(),
            access: HashMap::new(),
            codes: HashMap::new(),
            asks: IndexMap::new(),
        };
        let raw = match std::fs::read_to_string(&store.path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(store),
            Err(e) => return Err(format!("로그인 저장 파일을 못 읽음: {e}")),
        };
        let bad = || "로그인 저장 파일 모양이 틀림. 지우고 Claude 에서 다시 연결하세요".to_owned();
        let Ok(Value::Dict(top)) = loads(&raw) else { return Err(bad()) };
        if num(top.get("v")) != Some(1) {
            return Err(bad());
        }
        let list = |k: &str| match top.get(k) {
            Some(Value::List(l)) => Some(l.clone()),
            _ => None,
        };
        for c in list("clients").ok_or_else(bad)? {
            let Value::Dict(c) = c else { return Err(bad()) };
            let client = Client {
                id: text(c.get("id")).ok_or_else(bad)?,
                redirects: texts(c.get("redirects")).ok_or_else(bad)?,
                created: num(c.get("created")).ok_or_else(bad)?,
                used: num(c.get("used")).ok_or_else(bad)?,
            };
            store.clients.insert(client.id.clone(), client);
        }
        for g in list("grants").ok_or_else(bad)? {
            let Value::Dict(g) = g else { return Err(bad()) };
            let mut old = Vec::new();
            for o in texts(g.get("old_sha")).ok_or_else(bad)?.into_iter().zip(match g.get("old_at") {
                Some(Value::List(l)) => l.iter().map(|x| num(Some(x))).collect::<Option<Vec<u64>>>().ok_or_else(bad)?,
                _ => return Err(bad()),
            }) {
                old.push(o);
            }
            store.grants.push(Grant {
                id: text(g.get("id")).ok_or_else(bad)?,
                client: text(g.get("client")).ok_or_else(bad)?,
                created: num(g.get("created")).ok_or_else(bad)?,
                refresh: text(g.get("refresh")).ok_or_else(bad)?,
                refresh_exp: num(g.get("refresh_exp")).ok_or_else(bad)?,
                old,
            });
        }
        Ok(store)
    }

    fn dump(&self) -> String {
        let n = |x: u64| Value::int(x.into());
        let clients = self
            .clients
            .values()
            .map(|c| {
                Value::dict([
                    ("id", Value::Str(c.id.clone())),
                    ("redirects", Value::List(c.redirects.iter().cloned().map(Value::Str).collect())),
                    ("created", n(c.created)),
                    ("used", n(c.used)),
                ])
            })
            .collect();
        let grants = self
            .grants
            .iter()
            .map(|g| {
                Value::dict([
                    ("id", Value::Str(g.id.clone())),
                    ("client", Value::Str(g.client.clone())),
                    ("created", n(g.created)),
                    ("refresh", Value::Str(g.refresh.clone())),
                    ("refresh_exp", n(g.refresh_exp)),
                    ("old_sha", Value::List(g.old.iter().map(|(s, _)| Value::Str(s.clone())).collect())),
                    ("old_at", Value::List(g.old.iter().map(|(_, t)| n(*t)).collect())),
                ])
            })
            .collect();
        dumps(&Value::dict([("v", n(1)), ("clients", Value::List(clients)), ("grants", Value::List(grants))]), false, false)
    }

    /// 0600 으로 옆 파일에 쓰고 바꿔 끼운다.
    pub fn save(&self) -> Result<(), String> {
        let tmp = self.path.with_extension("tmp");
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        let mut f = opts.open(&tmp).map_err(|e| format!("로그인 저장 파일을 못 씀: {e}"))?;
        f.write_all(self.dump().as_bytes()).and_then(|()| f.sync_all()).map_err(|e| format!("로그인 저장 파일을 못 씀: {e}"))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| format!("로그인 저장 파일을 못 바꿔 끼움: {e}"))
    }

    /// 손님 등록(RFC 7591). 돌아갈 곳은 `allowed` 안의 것만, 공개 손님만 받는다. 가장 오래 안 쓴 손님부터 밀어낸다.
    pub fn register(&mut self, body: &Value, allowed: &[String], now: u64) -> Result<Value, Bad> {
        let Value::Dict(d) = body else { return Err(Bad("invalid_client_metadata")) };
        let redirects = texts(d.get("redirect_uris")).filter(|r| !r.is_empty()).ok_or(Bad("invalid_redirect_uri"))?;
        if redirects.len() > 4 || !redirects.iter().all(|r| allowed.contains(r)) {
            return Err(Bad("invalid_redirect_uri"));
        }
        if !matches!(d.get("token_endpoint_auth_method"), None | Some(Value::Str(_)))
            || text(d.get("token_endpoint_auth_method")).is_some_and(|m| m != "none")
        {
            return Err(Bad("invalid_client_metadata"));
        }
        let within = |k: &str, ok: &[&str]| match d.get(k) {
            None => true,
            v => texts(v).is_some_and(|l| l.iter().all(|x| ok.contains(&x.as_str()))),
        };
        if !within("grant_types", &["authorization_code", "refresh_token"]) || !within("response_types", &["code"]) {
            return Err(Bad("invalid_client_metadata"));
        }
        while self.clients.len() >= MAX_CLIENTS {
            let Some(oldest) = self.clients.values().min_by_key(|c| c.used).map(|c| c.id.clone()) else { break };
            self.drop_client(&oldest);
        }
        let id = format!("{CLIENT_PREFIX}{}", random(16).ok_or(Bad("server_error"))?);
        self.clients.insert(id.clone(), Client { id: id.clone(), redirects: redirects.clone(), created: now, used: now });
        let list = |v: &[&str]| Value::List(v.iter().map(|s| Value::str(*s)).collect());
        Ok(Value::dict([
            ("client_id", Value::Str(id)),
            ("client_id_issued_at", Value::int(now.into())),
            ("redirect_uris", Value::List(redirects.into_iter().map(Value::Str).collect())),
            ("token_endpoint_auth_method", Value::str("none")),
            ("grant_types", list(&["authorization_code", "refresh_token"])),
            ("response_types", list(&["code"])),
        ]))
    }

    fn drop_client(&mut self, id: &str) {
        self.clients.shift_remove(id);
        let gone: Vec<String> = self.grants.iter().filter(|g| g.client == id).map(|g| g.id.clone()).collect();
        for g in gone {
            self.drop_grant(&g);
        }
    }

    fn drop_grant(&mut self, id: &str) {
        self.grants.retain(|g| g.id != id);
        self.access.retain(|_, (g, _)| g != id);
    }

    /// 허락 화면을 여는 요청(GET). 맞으면 기다리는 요청의 id 다. 틀리면 화면에 적을 한 줄이다(돌아갈 곳으로 보내지 않는다).
    pub fn ask(&mut self, q: &IndexMap<String, Vec<String>>, conf: &Conf, now: u64) -> Result<String, &'static str> {
        const BAD: &str = "요청 모양이 틀려요. Claude 에서 다시 연결하세요";
        let one = |k: &str| once(q, k).map_err(|()| BAD);
        if one("response_type")? != Some("code") {
            return Err(BAD);
        }
        let client = one("client_id")?.and_then(|c| self.clients.get(c)).ok_or("모르는 손님이에요. Claude 에서 다시 연결하세요")?;
        let redirect = one("redirect_uri")?.filter(|r| client.redirects.iter().any(|x| x == r)).ok_or(BAD)?;
        let challenge = one("code_challenge")?.filter(|c| pkce_ok(c)).ok_or(BAD)?;
        if one("code_challenge_method")? != Some("S256") || !scope_ok(one("scope")?) {
            return Err(BAD);
        }
        if one("resource")?.is_some_and(|r| !conf.same_resource(r)) {
            return Err(BAD);
        }
        let state = match one("state")? {
            Some(s) if !state_ok(s) => return Err(BAD),
            s => s.map(str::to_owned),
        };
        let ask =
            Ask { client: client.id.clone(), redirect: redirect.to_owned(), challenge: challenge.to_owned(), state, exp: now + ASK_TTL };
        self.asks.retain(|_, a| a.exp > now);
        while self.asks.len() >= MAX_ASKS {
            self.asks.shift_remove_index(0);
        }
        let id = random(16).ok_or("내부 오류예요")?;
        self.asks.insert(id.clone(), ask);
        Ok(id)
    }

    pub fn asked(&self, id: &str, now: u64) -> Option<&Ask> {
        self.asks.get(id).filter(|a| a.exp > now)
    }

    /// 허락 화면의 답(POST). 돌아갈 곳 주소(코드나 access_denied 가 붙은 것)다. 요청은 한 번만 답할 수 있다.
    pub fn decide(&mut self, id: &str, allow: bool, conf: &Conf, now: u64) -> Result<String, &'static str> {
        let ask = self.asks.shift_remove(id).filter(|a| a.exp > now).ok_or("허락 요청이 지났어요. Claude 에서 다시 연결하세요")?;
        let mut pairs: Vec<(&str, String)> = Vec::new();
        if allow {
            let code = random(32).ok_or("내부 오류예요")?;
            self.codes.retain(|_, c| c.exp > now);
            self.codes.insert(
                sha(&code),
                Code { client: ask.client.clone(), redirect: ask.redirect.clone(), challenge: ask.challenge, exp: now + CODE_TTL },
            );
            pairs.push(("code", code));
        } else {
            pairs.push(("error", "access_denied".to_owned()));
        }
        if let Some(s) = ask.state {
            pairs.push(("state", s));
        }
        pairs.push(("iss", conf.public.clone()));
        let pairs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (*k, v.as_str())).collect();
        Ok(with_query(&ask.redirect, &pairs))
    }

    /// 토큰 길(RFC 6749 4.1.3, 6). `form` 은 `application/x-www-form-urlencoded` 본문을 푼 것이다.
    pub fn token(&mut self, form: &IndexMap<String, Vec<String>>, conf: &Conf, now: u64) -> Result<Value, Bad> {
        let one = |k: &str| once(form, k).map_err(|()| Bad("invalid_request"));
        if one("resource")?.is_some_and(|r| !conf.same_resource(r)) {
            return Err(Bad("invalid_target"));
        }
        if !scope_ok(one("scope")?) {
            return Err(Bad("invalid_scope"));
        }
        let client = one("client_id")?.ok_or(Bad("invalid_request"))?.to_owned();
        if !self.clients.contains_key(&client) {
            return Err(Bad("invalid_client"));
        }
        let grant = match one("grant_type")? {
            Some("authorization_code") => {
                let (Some(code), Some(redirect), Some(verifier)) = (one("code")?, one("redirect_uri")?, one("code_verifier")?) else {
                    return Err(Bad("invalid_request"));
                };
                // 코드는 맞든 틀리든 한 번 보면 없앤다
                let c = self.codes.remove(&sha(code)).filter(|c| c.exp > now).ok_or(Bad("invalid_grant"))?;
                if c.client != client || c.redirect != redirect || !pkce_ok(verifier) || s256(verifier) != c.challenge {
                    return Err(Bad("invalid_grant"));
                }
                while self.grants.len() >= MAX_GRANTS {
                    let id = self.grants[0].id.clone();
                    self.drop_grant(&id);
                }
                let id = random(16).ok_or(Bad("server_error"))?;
                self.grants.push(Grant {
                    id: id.clone(),
                    client: client.clone(),
                    created: now,
                    refresh: String::new(),
                    refresh_exp: 0,
                    old: Vec::new(),
                });
                id
            }
            Some("refresh_token") => {
                let raw = one("refresh_token")?.ok_or(Bad("invalid_request"))?;
                let key = sha(raw);
                let now_ok = |g: &Grant| g.refresh == key && g.refresh_exp > now && g.client == client;
                if let Some(g) = self.grants.iter().find(|g| now_ok(g)) {
                    g.id.clone()
                } else if let Some(g) = self.grants.iter().find(|g| g.old.iter().any(|(s, _)| *s == key)) {
                    let at = g.old.iter().find(|(s, _)| *s == key).map_or(0, |(_, t)| *t);
                    if g.client != client || at + REUSE_GRACE < now {
                        // 바뀐 지 오래된 갱신 토큰이 다시 왔다. 훔친 것으로 보고 이 허락을 끊는다
                        let id = g.id.clone();
                        self.drop_grant(&id);
                        return Err(Bad("invalid_grant"));
                    }
                    g.id.clone()
                } else {
                    return Err(Bad("invalid_grant"));
                }
            }
            Some(_) => return Err(Bad("unsupported_grant_type")),
            None => return Err(Bad("invalid_request")),
        };
        let (access, refresh) = (random(32).ok_or(Bad("server_error"))?, random(32).ok_or(Bad("server_error"))?);
        let (access, refresh) = (format!("{ACCESS_PREFIX}{access}"), format!("{REFRESH_PREFIX}{refresh}"));
        let g = self.grants.iter_mut().find(|g| g.id == grant).ok_or(Bad("server_error"))?;
        if !g.refresh.is_empty() {
            g.old.push((std::mem::take(&mut g.refresh), now));
            if g.old.len() > MAX_OLD {
                g.old.remove(0);
            }
        }
        g.refresh = sha(&refresh);
        g.refresh_exp = now + REFRESH_TTL;
        self.access.retain(|_, (_, exp)| *exp > now);
        self.access.insert(sha(&access), (grant, now + ACCESS_TTL));
        if let Some(c) = self.clients.get_mut(&client) {
            c.used = now;
        }
        Ok(Value::dict([
            ("access_token", Value::Str(access)),
            ("token_type", Value::str("Bearer")),
            ("expires_in", Value::int(ACCESS_TTL.into())),
            ("refresh_token", Value::Str(refresh)),
            ("scope", Value::str(SCOPE)),
        ]))
    }

    /// 접근 토큰이 살아 있나. 모양이 틀리면 찾아보지도 않는다.
    pub fn check(&self, token: &str, now: u64) -> bool {
        let shape = token.strip_prefix(ACCESS_PREFIX).is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        shape && self.access.get(&sha(token)).is_some_and(|(grant, exp)| *exp > now && self.grants.iter().any(|g| g.id == *grant))
    }

    /// 허락 수(로그와 시험용).
    pub fn grants(&self) -> usize {
        self.grants.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engram_core::url::parse_qs;

    const CB: &str = "https://claude.ai/api/mcp/auth_callback";

    fn conf(dir: &std::path::Path) -> Conf {
        Conf {
            public: "https://mcp.example.com:10000".to_owned(),
            authorize: "https://door.example.ts.net:8774/oauth/authorize".to_owned(),
            redirects: vec![CB.to_owned()],
            state: dir.join("oauth.json"),
        }
    }

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("engram-oauth-{}-{}", std::process::id(), random(4).unwrap()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn q(pairs: &[(&str, &str)]) -> IndexMap<String, Vec<String>> {
        parse_qs(&engram_core::py::urlencode(pairs))
    }

    fn reg(s: &mut Store, now: u64) -> String {
        let body = loads(&format!(r#"{{"redirect_uris":["{CB}"],"token_endpoint_auth_method":"none","client_name":"Claude"}}"#)).unwrap();
        match s.register(&body, &[CB.to_owned()], now).unwrap() {
            Value::Dict(d) => text(d.get("client_id")).unwrap(),
            _ => unreachable!(),
        }
    }

    const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";

    /// 등록 → 허락 → 코드 → 토큰. (접근, 갱신)
    fn login(s: &mut Store, c: &Conf, client: &str, now: u64) -> (String, String) {
        let id = s
            .ask(
                &q(&[
                    ("response_type", "code"),
                    ("client_id", client),
                    ("redirect_uri", CB),
                    ("code_challenge", &s256(VERIFIER)),
                    ("code_challenge_method", "S256"),
                    ("state", "st-1"),
                    ("scope", "engram"),
                    ("resource", "https://mcp.example.com:10000/mcp"),
                ]),
                c,
                now,
            )
            .unwrap();
        let to = s.decide(&id, true, c, now).unwrap();
        let back = parse_qs(to.split_once('?').unwrap().1);
        assert_eq!(back["state"], ["st-1"]);
        assert_eq!(back["iss"], ["https://mcp.example.com:10000"]);
        let code = back["code"][0].clone();
        let form = q(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", CB),
            ("client_id", client),
            ("code_verifier", VERIFIER),
        ]);
        let Value::Dict(t) = s.token(&form, c, now).unwrap() else { unreachable!() };
        assert_eq!((text(t.get("token_type")), num(t.get("expires_in"))), (Some("Bearer".to_owned()), Some(ACCESS_TTL)));
        // 같은 코드는 두 번 못 쓴다
        assert_eq!(s.token(&form, c, now), Err(Bad("invalid_grant")));
        (text(t.get("access_token")).unwrap(), text(t.get("refresh_token")).unwrap())
    }

    #[test]
    fn rfc7636_example() {
        assert_eq!(s256(VERIFIER), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(pkce_ok(VERIFIER) && !pkce_ok("short") && !pkce_ok(&"a".repeat(129)) && !pkce_ok(&format!("{}+", "a".repeat(43))));
    }

    #[test]
    fn metadata_points_at_two_doors() {
        let d = tmp();
        let c = conf(&d);
        let (Value::Dict(p), Value::Dict(m)) = (c.protected(), c.server()) else { unreachable!() };
        assert_eq!(p["resource"], Value::str("https://mcp.example.com:10000/mcp"));
        assert_eq!(p["authorization_servers"], Value::List(vec![Value::str("https://mcp.example.com:10000")]));
        assert_eq!(m["authorization_endpoint"], Value::str("https://door.example.ts.net:8774/oauth/authorize"));
        assert_eq!(m["token_endpoint"], Value::str("https://mcp.example.com:10000/oauth/token"));
        assert_eq!(m["token_endpoint_auth_methods_supported"], Value::List(vec![Value::str("none")]));
        assert!(!m.contains_key("client_id_metadata_document_supported"));
    }

    #[test]
    fn register_only_known_redirects_and_public_clients() {
        let d = tmp();
        let mut s = Store::open(conf(&d).state).unwrap();
        let allowed = [CB.to_owned()];
        for bad in [
            r#"{"redirect_uris":["https://evil.example/cb"]}"#,
            r#"{"redirect_uris":[]}"#,
            r#"{}"#,
            r#"[]"#,
            r#"{"redirect_uris":["https://claude.ai/api/mcp/auth_callback"],"token_endpoint_auth_method":"client_secret_post"}"#,
            r#"{"redirect_uris":["https://claude.ai/api/mcp/auth_callback"],"grant_types":["client_credentials"]}"#,
            r#"{"redirect_uris":["https://claude.ai/api/mcp/auth_callback/"]}"#,
        ] {
            assert!(s.register(&loads(bad).unwrap(), &allowed, 1).is_err(), "{bad}");
        }
        assert!(s.clients.is_empty());
        // 손님은 스무 명까지, 가장 오래 안 쓴 손님부터 밀린다
        let first = reg(&mut s, 1);
        for t in 2..=25 {
            reg(&mut s, t);
        }
        assert_eq!(s.clients.len(), MAX_CLIENTS);
        assert!(!s.clients.contains_key(&first) && first.starts_with(CLIENT_PREFIX));
    }

    #[test]
    fn ask_checks_every_field_before_the_page() {
        let d = tmp();
        let c = conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let client = reg(&mut s, 1);
        let ch = s256(VERIFIER);
        let base = vec![
            ("response_type", "code"),
            ("client_id", client.as_str()),
            ("redirect_uri", CB),
            ("code_challenge", ch.as_str()),
            ("code_challenge_method", "S256"),
        ];
        assert!(s.ask(&q(&base), &c, 1).is_ok());
        let with = |k: &'static str, v: &str| {
            let mut b: Vec<(&str, String)> = base.iter().map(|(a, b)| (*a, (*b).to_owned())).filter(|(a, _)| *a != k).collect();
            if !v.is_empty() {
                b.push((k, v.to_owned()));
            }
            b
        };
        for (k, v) in [
            ("response_type", "token"),
            ("client_id", "emc_nope"),
            ("redirect_uri", "https://evil.example/cb"),
            ("code_challenge", "short"),
            ("code_challenge_method", "plain"),
            ("code_challenge_method", ""),
            ("scope", "engram admin"),
            ("resource", "https://other.example/mcp"),
            ("state", "a b"),
        ] {
            let pairs = with(k, v);
            let pairs: Vec<(&str, &str)> = pairs.iter().map(|(a, b)| (*a, b.as_str())).collect();
            assert!(s.ask(&q(&pairs), &c, 1).is_err(), "{k}={v}");
        }
        // 같은 칸이 두 번이면 거절
        let mut twice = base.clone();
        twice.push(("redirect_uri", CB));
        assert!(s.ask(&q(&twice), &c, 1).is_err());
        // 기다리는 요청은 10분 뒤 없다. 거절하면 코드 없이 돌아간다
        let id = s.ask(&q(&base), &c, 100).unwrap();
        assert!(s.asked(&id, 100 + ASK_TTL - 1).is_some() && s.asked(&id, 100 + ASK_TTL).is_none());
        assert!(s.decide(&id, true, &c, 100 + ASK_TTL).is_err());
        let id = s.ask(&q(&base), &c, 100).unwrap();
        let to = s.decide(&id, false, &c, 101).unwrap();
        assert!(to.starts_with(&format!("{CB}?error=access_denied&iss=")), "{to}");
        assert!(s.decide(&id, true, &c, 101).is_err(), "한 번만 답한다");
    }

    #[test]
    fn code_needs_the_same_client_redirect_and_verifier() {
        let d = tmp();
        let c = conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let client = reg(&mut s, 1);
        let other = reg(&mut s, 1);
        let ask = |s: &mut Store| {
            let id = s
                .ask(
                    &q(&[
                        ("response_type", "code"),
                        ("client_id", &client),
                        ("redirect_uri", CB),
                        ("code_challenge", &s256(VERIFIER)),
                        ("code_challenge_method", "S256"),
                    ]),
                    &c,
                    10,
                )
                .unwrap();
            let to = s.decide(&id, true, &c, 10).unwrap();
            parse_qs(to.split_once('?').unwrap().1)["code"][0].clone()
        };
        let wrong = "x".repeat(43);
        for (who, verifier, now) in
            [(other.as_str(), VERIFIER, 10), (client.as_str(), wrong.as_str(), 10), (client.as_str(), VERIFIER, 10 + CODE_TTL)]
        {
            let code = ask(&mut s);
            let form = q(&[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", CB),
                ("client_id", who),
                ("code_verifier", verifier),
            ]);
            assert_eq!(s.token(&form, &c, now), Err(Bad("invalid_grant")), "{who} {verifier} {now}");
            // 틀린 한 번으로 코드는 없어진다
            let form = q(&[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", CB),
                ("client_id", &client),
                ("code_verifier", VERIFIER),
            ]);
            assert_eq!(s.token(&form, &c, 10), Err(Bad("invalid_grant")));
        }
        assert_eq!(s.token(&q(&[("grant_type", "password"), ("client_id", &client)]), &c, 10), Err(Bad("unsupported_grant_type")));
        assert_eq!(
            s.token(&q(&[("grant_type", "refresh_token"), ("client_id", "emc_x"), ("refresh_token", "y")]), &c, 10),
            Err(Bad("invalid_client"))
        );
        assert_eq!(s.grants(), 0);
    }

    #[test]
    fn access_expires_and_refresh_rotates() {
        let d = tmp();
        let c = conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let client = reg(&mut s, 1);
        let (access, refresh) = login(&mut s, &c, &client, 1000);
        assert!(s.check(&access, 1000) && s.check(&access, 1000 + ACCESS_TTL - 1) && !s.check(&access, 1000 + ACCESS_TTL));
        assert!(!s.check(&refresh, 1000) && !s.check("ema_nope", 1000));
        let form = |rt: &str| q(&[("grant_type", "refresh_token"), ("refresh_token", rt), ("client_id", &client)]);
        let Value::Dict(t) = s.token(&form(&refresh), &c, 2000).unwrap() else { unreachable!() };
        let (a2, r2) = (text(t.get("access_token")).unwrap(), text(t.get("refresh_token")).unwrap());
        assert!(s.check(&a2, 2000) && r2 != refresh);
        // 바로 전 갱신 토큰은 2분 안에는 한 번 더 된다(답을 못 받고 다시 보낸 손님)
        let Value::Dict(t) = s.token(&form(&refresh), &c, 2000 + REUSE_GRACE).unwrap() else { unreachable!() };
        let r3 = text(t.get("refresh_token")).unwrap();
        // 그보다 오래된 옛 갱신 토큰이 오면 허락을 통째로 끊는다. 지금 토큰도 같이 죽는다
        assert_eq!(s.token(&form(&refresh), &c, 2000 + REUSE_GRACE + 1), Err(Bad("invalid_grant")));
        assert_eq!(s.grants(), 0);
        assert!(!s.check(&a2, 2001));
        assert_eq!(s.token(&form(&r3), &c, 2200), Err(Bad("invalid_grant")));
        // 갱신 토큰은 30일 뒤 죽는다
        let (_, refresh) = login(&mut s, &c, &client, 5000);
        assert_eq!(s.token(&form(&refresh), &c, 5000 + REFRESH_TTL), Err(Bad("invalid_grant")));
    }

    #[test]
    fn saved_state_survives_a_restart_without_access_tokens() {
        let d = tmp();
        let c = conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let client = reg(&mut s, 1);
        let (access, refresh) = login(&mut s, &c, &client, 1000);
        let (_, _) = {
            let form = q(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &client)]);
            let Value::Dict(t) = s.token(&form, &c, 1100).unwrap() else { unreachable!() };
            (text(t.get("access_token")).unwrap(), text(t.get("refresh_token")).unwrap())
        };
        s.save().unwrap();
        let mode = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&c.state).unwrap().permissions());
        assert_eq!(mode & 0o777, 0o600);
        let raw = std::fs::read_to_string(&c.state).unwrap();
        assert!(!raw.contains(&refresh) && !raw.contains(&access), "원문 토큰은 적지 않는다");
        let again = Store::open(c.state.clone()).unwrap();
        assert_eq!((again.clients.len(), again.grants.clone()), (s.clients.len(), s.grants.clone()));
        assert!(!again.check(&access, 1001), "접근 토큰은 다시 띄우면 없다");
        std::fs::write(&c.state, "{}").unwrap();
        assert!(Store::open(c.state.clone()).is_err());
    }
}
