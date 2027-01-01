//! 바깥 문의 로그인(`[mcp.oauth]`). 맞춤 커넥터(claude.ai 와 다른 에이전트 앱)가 쓰는 OAuth 2.1 의 좁은 판이다.
//!
//! - 허락과 토큰은 앱([`App`]) 하나에 묶인다. 늘 있는 앱은 `claude`(`[mcp.oauth] redirect_uris`, 기본 claude.ai 하나)이고,
//!   다른 앱은 설정 `[mcp.apps.<이름>]` 이다(`http.rs`). 앱마다 돌아갈 곳이 다르고 겹치지 않아서, 등록한 돌아갈 곳이 어느 앱인지 정한다.
//! - 손님 등록은 DCR(RFC 7591)이나 미리 등록(앱 설정 `client_id`)이다. 돌아갈 곳은 그 앱의 목록과 글자 그대로 같아야 한다(앞부분 맞추기 없음).
//!   공개 손님(비밀 없음)이 기본이고, 등록 때 `client_secret_basic`·`client_secret_post` 를 고르면 비밀(`ems_`)을 한 번 준다.
//! - 허락 코드(authorization code)와 PKCE S256 만. 코드는 5분, 한 번만 쓴다.
//! - 접근 토큰(`ema_`)은 1시간이고 메모리에만 둔다(문을 다시 띄우면 손님이 갱신한다). 갱신 토큰(`emr_`)은 30일이고 쓸 때마다 바뀐다.
//!   바뀐 뒤 2분이 지난 옛 갱신 토큰이 오면 훔친 것으로 보고 그 허락을 통째로 끊는다.
//!   앱 설정이 `rotate_refresh = false` 면 받은 갱신 토큰을 그대로 돌려주고 기한만 늘린다(제미나이 안내). 그 앱은 훔친 토큰 찾기가 없다.
//! - 저장 파일(`state_file`)에는 손님과 허락만 있고 토큰과 비밀은 sha256 만 적는다. 0600 으로 쓰고 바꿔 끼운다.
//!   설정에서 빠졌거나 꺼진 앱의 손님과 허락은 띄울 때 지운다([`Store::prune`]). 앱 하나만 끊는 길이다.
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
/// 손님 수의 끝. 허락 수의 끝(앱마다 [`MAX_GRANTS`])보다 넉넉해서, 등록을 몰아 보내도 허락이 있는 손님은 밀리지 않는다.
const MAX_CLIENTS: usize = 40;
/// 앱 하나의 허락 수 끝. 넘으면 그 앱의 가장 오래된 허락부터 끊는다(다른 앱의 허락은 건드리지 않는다).
const MAX_GRANTS: usize = 10;
const MAX_ASKS: usize = 20;
const MAX_OLD: usize = 20;
/// 손님 등록 한 번에 받는 돌아갈 곳 수. Gemini 는 구글 돌아갈 곳 여섯을 한꺼번에 보낸다.
pub const MAX_REDIRECTS: usize = 8;
/// 이 문이 내주는 범위 이름. 뜻은 도구 목록이 정한다.
pub const SCOPE: &str = "engram";
const SCOPES: [&str; 2] = [SCOPE, "offline_access"];
pub const ACCESS_PREFIX: &str = "ema_";
const REFRESH_PREFIX: &str = "emr_";
const CLIENT_PREFIX: &str = "emc_";
/// 손님 비밀(등록 때 한 번 주거나, 미리 등록한 손님에게 주인이 만들어 넣는 값)의 머리.
pub const SECRET_PREFIX: &str = "ems_";
/// 늘 있는 앱(claude.ai 커넥터).
pub const CLAUDE: &str = "claude";
const AUTH_METHODS: [&str; 3] = ["none", "client_secret_basic", "client_secret_post"];

/// 미리 등록한 손님(앱 설정 화면에 주인이 넣는 클라이언트 ID와 비밀).
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub id: String,
    /// 비밀의 sha256 16진수(소문자). 없으면 공개 손님이다.
    pub secret: Option<String>,
}

/// 앱 하나. 허락과 토큰이 이 이름에 묶인다.
#[derive(Clone, Debug, PartialEq)]
pub struct App {
    /// `claude` 나 설정 `[mcp.apps.<이름>]` 의 이름.
    pub name: String,
    /// 허락 화면에 보일 이름.
    pub label: String,
    /// 받는 돌아갈 곳(글자 그대로 비교). 앱끼리 겹치지 않는다(설정이 본다).
    pub redirects: Vec<String>,
    pub preset: Option<Preset>,
    /// 갱신 토큰을 쓸 때마다 바꾸나.
    pub rotate: bool,
}

/// 설정 `[mcp.oauth]` 와 OAuth 를 쓰는 앱들.
pub struct Conf {
    /// 바깥 주소(`https://이름[:포트]`, 끝 `/` 없음). 발급자(issuer)이고, 그 뒤 `/mcp` 가 자원이다.
    pub public: String,
    /// 허락 화면 주소(tailnet 안, 브라우저가 여는 곳).
    pub authorize: String,
    /// 첫 칸은 `claude` 다.
    pub apps: Vec<App>,
    pub state: PathBuf,
}

impl Conf {
    pub fn resource(&self) -> String {
        format!("{}/mcp", self.public)
    }

    pub fn resource_metadata_url(&self) -> String {
        format!("{}/.well-known/oauth-protected-resource", self.public)
    }

    pub fn app(&self, name: &str) -> Option<&App> {
        self.apps.iter().find(|a| a.name == name)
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

    /// RFC 8414 발급자 정보. CIMD 는 알리지 않는다(손님 문서를 받아 오지 않는다). 손님은 그러면 DCR 로 등록한다.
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
            ("token_endpoint_auth_methods_supported", list(&AUTH_METHODS)),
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

/// 허락 화면을 열지 않은 까닭. `shown` 은 화면에 적는 한 줄, `field` 는 로그에 남기는 칸 이름이다(값은 남기지 않는다).
#[derive(Debug, PartialEq)]
pub struct Refused {
    pub shown: &'static str,
    pub field: &'static str,
}

/// 손님 하나(DCR 로 등록).
#[derive(Clone, Debug, PartialEq)]
struct Client {
    id: String,
    /// 등록할 때 돌아갈 곳이 정한 앱.
    app: String,
    redirects: Vec<String>,
    /// 비밀의 sha256 16진수. 없으면 공개 손님이다.
    secret: Option<String>,
    created: u64,
    used: u64,
}

/// 허락 하나. 갱신 토큰이 바뀌어도 같은 허락이다.
#[derive(Clone, Debug, PartialEq)]
struct Grant {
    id: String,
    client: String,
    app: String,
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
    pub app: String,
    pub redirect: String,
    challenge: String,
    state: Option<String>,
    exp: u64,
}

/// 손님 id 로 찾은 손님(등록한 손님이거나 미리 등록한 손님).
struct Who<'a> {
    app: &'a str,
    redirects: &'a [String],
    secret: Option<&'a str>,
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

pub fn sha(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// 길이까지 끝까지 비교한다(처음 다른 자리에서 멈추지 않는다).
fn same_text(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// 난수 `n` 바이트의 16진수. 못 읽으면 None(부르는 쪽이 server_error).
fn random(n: usize) -> Option<String> {
    let mut b = vec![0u8; n];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).ok()?;
    Some(hex(&b))
}

/// 주인이 앱 설정에 넣을 새 값(`머리 + 16진수 64자`)과 그 sha256. 설정에는 sha256 만 적는다.
pub fn new_value(prefix: &str) -> Option<(String, String)> {
    let v = format!("{prefix}{}", random(32)?);
    let h = sha(&v);
    Some((v, h))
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

/// `state` 의 가장 긴 길이. 표준(RFC 6749)에는 한도가 없고, Gemini 는 1,100자 넘게 보낸다.
const STATE_MAX: usize = 4096;

/// `state` 는 손님이 정하는 글자다. 돌아갈 곳 주소에 실어 보내니 길이와 글자만 본다.
fn state_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= STATE_MAX && s.bytes().all(|b| (0x21..0x7f).contains(&b))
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
    /// 판 1(앱 칸이 없던 때)의 손님과 허락은 모두 `claude` 것이다. 쓸 때는 판 2로 쓴다. 옛 실행 파일은 판 2를 못 읽고 멈춘다
    /// (다른 앱의 허락이 claude 것으로 살아나지 않게 한다). 되돌릴 때는 배포 전에 떠 둔 판 1 사본을 다시 놓는다.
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
        let bad = || "로그인 저장 파일 모양이 틀림. 지우고 앱에서 다시 연결하세요".to_owned();
        let Ok(Value::Dict(top)) = loads(&raw) else { return Err(bad()) };
        let v = num(top.get("v"));
        if v != Some(1) && v != Some(2) {
            return Err(bad());
        }
        let app = |d: &IndexMap<String, Value>| match d.get("app") {
            None if v == Some(1) => Some(CLAUDE.to_owned()),
            a => text(a).filter(|a| !a.is_empty()),
        };
        let list = |k: &str| match top.get(k) {
            Some(Value::List(l)) => Some(l.clone()),
            _ => None,
        };
        for c in list("clients").ok_or_else(bad)? {
            let Value::Dict(c) = c else { return Err(bad()) };
            let secret = match c.get("secret") {
                None | Some(Value::Null) => None,
                s => Some(text(s).ok_or_else(bad)?),
            };
            let client = Client {
                id: text(c.get("id")).ok_or_else(bad)?,
                app: app(&c).ok_or_else(bad)?,
                redirects: texts(c.get("redirects")).ok_or_else(bad)?,
                secret,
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
                app: app(&g).ok_or_else(bad)?,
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
                    ("app", Value::Str(c.app.clone())),
                    ("redirects", Value::List(c.redirects.iter().cloned().map(Value::Str).collect())),
                    ("secret", c.secret.clone().map_or(Value::Null, Value::Str)),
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
                    ("app", Value::Str(g.app.clone())),
                    ("created", n(g.created)),
                    ("refresh", Value::Str(g.refresh.clone())),
                    ("refresh_exp", n(g.refresh_exp)),
                    ("old_sha", Value::List(g.old.iter().map(|(s, _)| Value::Str(s.clone())).collect())),
                    ("old_at", Value::List(g.old.iter().map(|(_, t)| n(*t)).collect())),
                ])
            })
            .collect();
        dumps(&Value::dict([("v", n(2)), ("clients", Value::List(clients)), ("grants", Value::List(grants))]), false, false)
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

    /// 손님 id 의 앱, 돌아갈 곳, 비밀. 설정에서 빠진 앱의 손님은 없는 손님이다.
    fn who<'a>(&'a self, id: &str, conf: &'a Conf) -> Option<Who<'a>> {
        if let Some(c) = self.clients.get(id) {
            conf.app(&c.app)?;
            return Some(Who { app: &c.app, redirects: &c.redirects, secret: c.secret.as_deref() });
        }
        conf.apps.iter().find_map(|a| {
            let p = a.preset.as_ref().filter(|p| p.id == id)?;
            Some(Who { app: &a.name, redirects: &a.redirects, secret: p.secret.as_deref() })
        })
    }

    /// 손님 등록(RFC 7591). 돌아갈 곳이 모두 한 앱의 목록 안이어야 하고, 그 앱의 손님이 된다. 답과 앱 이름이다.
    /// 손님이 넘치면 허락이 없는 손님 중 가장 오래 안 쓴 손님부터 밀어낸다.
    pub fn register(&mut self, body: &Value, conf: &Conf, now: u64) -> Result<(Value, String), Bad> {
        let Value::Dict(d) = body else { return Err(Bad("invalid_client_metadata")) };
        let redirects = texts(d.get("redirect_uris")).filter(|r| !r.is_empty()).ok_or(Bad("invalid_redirect_uri"))?;
        if redirects.len() > MAX_REDIRECTS {
            return Err(Bad("invalid_redirect_uri"));
        }
        let app = conf
            .apps
            .iter()
            .find(|a| redirects.iter().all(|r| a.redirects.contains(r)))
            .map(|a| a.name.clone())
            .ok_or(Bad("invalid_redirect_uri"))?;
        let method = match d.get("token_endpoint_auth_method") {
            None => "none",
            Some(Value::Str(m)) => AUTH_METHODS.into_iter().find(|x| x == m).ok_or(Bad("invalid_client_metadata"))?,
            Some(_) => return Err(Bad("invalid_client_metadata")),
        };
        let within = |k: &str, ok: &[&str]| match d.get(k) {
            None => true,
            v => texts(v).is_some_and(|l| l.iter().all(|x| ok.contains(&x.as_str()))),
        };
        if !within("grant_types", &["authorization_code", "refresh_token"]) || !within("response_types", &["code"]) {
            return Err(Bad("invalid_client_metadata"));
        }
        while self.clients.len() >= MAX_CLIENTS {
            let idle = self.clients.values().filter(|c| !self.grants.iter().any(|g| g.client == c.id)).min_by_key(|c| c.used);
            let Some(victim) = idle.or_else(|| self.clients.values().min_by_key(|c| c.used)).map(|c| c.id.clone()) else { break };
            self.drop_client(&victim);
        }
        let id = format!("{CLIENT_PREFIX}{}", random(16).ok_or(Bad("server_error"))?);
        let secret = if method == "none" { None } else { Some(new_value(SECRET_PREFIX).ok_or(Bad("server_error"))?) };
        self.clients.insert(
            id.clone(),
            Client {
                id: id.clone(),
                app: app.clone(),
                redirects: redirects.clone(),
                secret: secret.as_ref().map(|(_, h)| h.clone()),
                created: now,
                used: now,
            },
        );
        let list = |v: &[&str]| Value::List(v.iter().map(|s| Value::str(*s)).collect());
        let mut out = vec![
            ("client_id", Value::Str(id)),
            ("client_id_issued_at", Value::int(now.into())),
            ("redirect_uris", Value::List(redirects.into_iter().map(Value::Str).collect())),
            ("token_endpoint_auth_method", Value::str(method)),
            ("grant_types", list(&["authorization_code", "refresh_token"])),
            ("response_types", list(&["code"])),
        ];
        if let Some((raw, _)) = secret {
            out.push(("client_secret", Value::Str(raw)));
            out.push(("client_secret_expires_at", Value::int(0.into())));
        }
        Ok((Value::Dict(out.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()), app))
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

    /// 설정에 없는 앱(빠졌거나 꺼진 앱)의 손님과 허락, 손님이 없어졌거나 앱이 바뀐 허락을 지운다. (지운 손님 수, 지운 허락 수).
    pub fn prune(&mut self, conf: &Conf) -> (usize, usize) {
        let before = self.grants.len();
        let clients: Vec<String> = self.clients.values().filter(|c| conf.app(&c.app).is_none()).map(|c| c.id.clone()).collect();
        for c in &clients {
            self.drop_client(c);
        }
        let grants: Vec<String> =
            self.grants.iter().filter(|g| self.who(&g.client, conf).is_none_or(|w| w.app != g.app)).map(|g| g.id.clone()).collect();
        for g in &grants {
            self.drop_grant(g);
        }
        (clients.len(), before - self.grants.len())
    }

    /// 허락 화면을 여는 요청(GET). 맞으면 기다리는 요청의 id 다. 틀리면 화면에 적을 한 줄과 걸린 칸이다(돌아갈 곳으로 보내지 않는다).
    pub fn ask(&mut self, q: &IndexMap<String, Vec<String>>, conf: &Conf, now: u64) -> Result<String, Refused> {
        const BAD: &str = "요청 모양이 틀려요. 앱에서 다시 연결하세요";
        let bad = |field: &'static str| Refused { shown: BAD, field };
        let one = |k: &'static str| once(q, k).map_err(|()| bad(k));
        if one("response_type")? != Some("code") {
            return Err(bad("response_type"));
        }
        let client = one("client_id")?.ok_or(bad("client_id"))?;
        let who = self
            .who(client, conf)
            .ok_or(Refused { shown: "모르는 손님이에요. 앱에서 다시 연결하세요", field: "client_id" })?;
        // 등록한 뒤 설정에서 뺀 돌아갈 곳도 받지 않는다
        let allowed = conf.app(who.app).map_or(&[][..], |a| a.redirects.as_slice());
        let redirect = one("redirect_uri")?
            .filter(|r| who.redirects.iter().any(|x| x == r) && allowed.iter().any(|x| x == r))
            .ok_or(bad("redirect_uri"))?;
        let challenge = one("code_challenge")?.filter(|c| pkce_ok(c)).ok_or(bad("code_challenge"))?;
        if one("code_challenge_method")? != Some("S256") {
            return Err(bad("code_challenge_method"));
        }
        if !scope_ok(one("scope")?) {
            return Err(bad("scope"));
        }
        if one("resource")?.is_some_and(|r| !conf.same_resource(r)) {
            return Err(bad("resource"));
        }
        let state = match one("state")? {
            Some(s) if !state_ok(s) => return Err(bad("state")),
            s => s.map(str::to_owned),
        };
        let ask = Ask {
            client: client.to_owned(),
            app: who.app.to_owned(),
            redirect: redirect.to_owned(),
            challenge: challenge.to_owned(),
            state,
            exp: now + ASK_TTL,
        };
        self.asks.retain(|_, a| a.exp > now);
        while self.asks.len() >= MAX_ASKS {
            self.asks.shift_remove_index(0);
        }
        let id = random(16).ok_or(Refused { shown: "내부 오류예요", field: "random" })?;
        self.asks.insert(id.clone(), ask);
        Ok(id)
    }

    pub fn asked(&self, id: &str, now: u64) -> Option<&Ask> {
        self.asks.get(id).filter(|a| a.exp > now)
    }

    /// 허락 화면의 답(POST). (돌아갈 곳 주소(코드나 access_denied 가 붙은 것), 앱 이름)이다. 요청은 한 번만 답할 수 있다.
    pub fn decide(&mut self, id: &str, allow: bool, conf: &Conf, now: u64) -> Result<(String, String), &'static str> {
        let ask = self.asks.shift_remove(id).filter(|a| a.exp > now).ok_or("허락 요청이 지났어요. 앱에서 다시 연결하세요")?;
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
        Ok((with_query(&ask.redirect, &pairs), ask.app))
    }

    /// 토큰 길(RFC 6749 4.1.3, 6). `form` 은 `application/x-www-form-urlencoded` 본문을 푼 것이고,
    /// `basic` 은 `Authorization: Basic` 의 (손님 id, 비밀)이다(RFC 6749 2.3.1). 비밀이 있는 손님은 둘 중 한 곳으로만 비밀을 보낸다.
    pub fn token(
        &mut self,
        form: &IndexMap<String, Vec<String>>,
        basic: Option<(&str, &str)>,
        conf: &Conf,
        now: u64,
    ) -> Result<Value, Bad> {
        let one = |k: &str| once(form, k).map_err(|()| Bad("invalid_request"));
        if one("resource")?.is_some_and(|r| !conf.same_resource(r)) {
            return Err(Bad("invalid_target"));
        }
        if !scope_ok(one("scope")?) {
            return Err(Bad("invalid_scope"));
        }
        let posted = one("client_secret")?.filter(|s| !s.is_empty());
        let (client, given) = match basic {
            Some((id, secret)) => {
                if posted.is_some() {
                    return Err(Bad("invalid_request"));
                }
                if one("client_id")?.is_some_and(|f| f != id) {
                    return Err(Bad("invalid_client"));
                }
                (id.to_owned(), Some(secret).filter(|s| !s.is_empty()))
            }
            None => (one("client_id")?.ok_or(Bad("invalid_request"))?.to_owned(), posted),
        };
        let (app, rotate) = {
            let who = self.who(&client, conf).ok_or(Bad("invalid_client"))?;
            let ok = match (who.secret, given) {
                (Some(want), Some(got)) => same_text(want, &sha(got)),
                (None, None) => true,
                _ => false,
            };
            if !ok {
                return Err(Bad("invalid_client"));
            }
            (who.app.to_owned(), conf.app(who.app).is_none_or(|a| a.rotate))
        };
        // 돌려줄 갱신 토큰을 그대로 두는 경우(회전하지 않는 앱의 갱신)
        let (grant, keep) = match one("grant_type")? {
            Some("authorization_code") => {
                let (Some(code), Some(redirect), Some(verifier)) = (one("code")?, one("redirect_uri")?, one("code_verifier")?) else {
                    return Err(Bad("invalid_request"));
                };
                // 코드는 맞든 틀리든 한 번 보면 없앤다
                let c = self.codes.remove(&sha(code)).filter(|c| c.exp > now).ok_or(Bad("invalid_grant"))?;
                if c.client != client || c.redirect != redirect || !pkce_ok(verifier) || s256(verifier) != c.challenge {
                    return Err(Bad("invalid_grant"));
                }
                while self.grants.iter().filter(|g| g.app == app).count() >= MAX_GRANTS {
                    let Some(id) = self.grants.iter().find(|g| g.app == app).map(|g| g.id.clone()) else { break };
                    self.drop_grant(&id);
                }
                let id = random(16).ok_or(Bad("server_error"))?;
                self.grants.push(Grant {
                    id: id.clone(),
                    client: client.clone(),
                    app: app.clone(),
                    created: now,
                    refresh: String::new(),
                    refresh_exp: 0,
                    old: Vec::new(),
                });
                (id, None)
            }
            Some("refresh_token") => {
                let raw = one("refresh_token")?.ok_or(Bad("invalid_request"))?;
                let key = sha(raw);
                let now_ok = |g: &Grant| g.refresh == key && g.refresh_exp > now && g.client == client;
                if let Some(g) = self.grants.iter().find(|g| now_ok(g)) {
                    (g.id.clone(), (!rotate).then(|| raw.to_owned()))
                } else if let Some(g) = self.grants.iter().find(|g| g.old.iter().any(|(s, _)| *s == key)) {
                    let at = g.old.iter().find(|(s, _)| *s == key).map_or(0, |(_, t)| *t);
                    if g.client != client || at + REUSE_GRACE < now {
                        // 바뀐 지 오래된 갱신 토큰이 다시 왔다. 훔친 것으로 보고 이 허락을 끊는다
                        let id = g.id.clone();
                        self.drop_grant(&id);
                        return Err(Bad("invalid_grant"));
                    }
                    (g.id.clone(), None)
                } else {
                    return Err(Bad("invalid_grant"));
                }
            }
            Some(_) => return Err(Bad("unsupported_grant_type")),
            None => return Err(Bad("invalid_request")),
        };
        let access = format!("{ACCESS_PREFIX}{}", random(32).ok_or(Bad("server_error"))?);
        let g = self.grants.iter_mut().find(|g| g.id == grant).ok_or(Bad("server_error"))?;
        let refresh = match keep {
            Some(raw) => raw,
            None => {
                let refresh = format!("{REFRESH_PREFIX}{}", random(32).ok_or(Bad("server_error"))?);
                if !g.refresh.is_empty() {
                    g.old.push((std::mem::take(&mut g.refresh), now));
                    if g.old.len() > MAX_OLD {
                        g.old.remove(0);
                    }
                }
                g.refresh = sha(&refresh);
                refresh
            }
        };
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

    /// 접근 토큰이 살아 있으면 그 허락의 앱 이름이다. 모양이 틀리면 찾아보지도 않는다.
    pub fn check(&self, token: &str, now: u64) -> Option<&str> {
        let shape = token.strip_prefix(ACCESS_PREFIX).is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        if !shape {
            return None;
        }
        let (grant, _) = self.access.get(&sha(token)).filter(|(_, exp)| *exp > now)?;
        self.grants.iter().find(|g| g.id == *grant).map(|g| g.app.as_str())
    }

    /// 허락 수(로그와 시험용).
    pub fn grants(&self) -> usize {
        self.grants.len()
    }

    /// 앱 하나의 허락 수.
    pub fn grants_of(&self, app: &str) -> usize {
        self.grants.iter().filter(|g| g.app == app).count()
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
            apps: vec![App {
                name: CLAUDE.to_owned(),
                label: "Claude".to_owned(),
                redirects: vec![CB.to_owned()],
                preset: None,
                rotate: true,
            }],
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

    fn reg(s: &mut Store, c: &Conf, now: u64) -> String {
        reg_to(s, c, CB, now)
    }

    fn reg_to(s: &mut Store, c: &Conf, cb: &str, now: u64) -> String {
        let body = loads(&format!(r#"{{"redirect_uris":["{cb}"],"token_endpoint_auth_method":"none","client_name":"Claude"}}"#)).unwrap();
        match s.register(&body, c, now).unwrap().0 {
            Value::Dict(d) => text(d.get("client_id")).unwrap(),
            _ => unreachable!(),
        }
    }

    const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";

    /// 등록 → 허락 → 코드 → 토큰. (접근, 갱신)
    fn login(s: &mut Store, c: &Conf, client: &str, now: u64) -> (String, String) {
        login_to(s, c, client, CB, None, now)
    }

    fn login_to(s: &mut Store, c: &Conf, client: &str, cb: &str, basic: Option<(&str, &str)>, now: u64) -> (String, String) {
        let id = s
            .ask(
                &q(&[
                    ("response_type", "code"),
                    ("client_id", client),
                    ("redirect_uri", cb),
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
        let (to, _) = s.decide(&id, true, c, now).unwrap();
        let back = parse_qs(to.split_once('?').unwrap().1);
        assert_eq!(back["state"], ["st-1"]);
        assert_eq!(back["iss"], ["https://mcp.example.com:10000"]);
        let code = back["code"][0].clone();
        let form = q(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", cb),
            ("client_id", client),
            ("code_verifier", VERIFIER),
        ]);
        let Value::Dict(t) = s.token(&form, basic, c, now).unwrap() else { unreachable!() };
        assert_eq!((text(t.get("token_type")), num(t.get("expires_in"))), (Some("Bearer".to_owned()), Some(ACCESS_TTL)));
        // 같은 코드는 두 번 못 쓴다
        assert_eq!(s.token(&form, basic, c, now), Err(Bad("invalid_grant")));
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
        assert_eq!(
            m["token_endpoint_auth_methods_supported"],
            Value::List(vec![Value::str("none"), Value::str("client_secret_basic"), Value::str("client_secret_post")])
        );
        assert!(!m.contains_key("client_id_metadata_document_supported"));
    }

    #[test]
    fn register_only_known_redirects() {
        let d = tmp();
        let c = conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        for bad in [
            r#"{"redirect_uris":["https://evil.example/cb"]}"#,
            r#"{"redirect_uris":[]}"#,
            r#"{}"#,
            r#"[]"#,
            r#"{"redirect_uris":["https://claude.ai/api/mcp/auth_callback"],"token_endpoint_auth_method":"private_key_jwt"}"#,
            r#"{"redirect_uris":["https://claude.ai/api/mcp/auth_callback"],"token_endpoint_auth_method":1}"#,
            r#"{"redirect_uris":["https://claude.ai/api/mcp/auth_callback"],"grant_types":["client_credentials"]}"#,
            r#"{"redirect_uris":["https://claude.ai/api/mcp/auth_callback/"]}"#,
        ] {
            assert!(s.register(&loads(bad).unwrap(), &c, 1).is_err(), "{bad}");
        }
        assert!(s.clients.is_empty());
        // 손님은 마흔 명까지, 허락이 없는 손님 중 가장 오래 안 쓴 손님부터 밀린다. 허락이 있는 손님은 남는다
        let kept = reg(&mut s, &c, 1);
        login(&mut s, &c, &kept, 1);
        let first = reg(&mut s, &c, 2);
        for t in 3..=60 {
            reg(&mut s, &c, t);
        }
        assert_eq!(s.clients.len(), MAX_CLIENTS);
        assert!(!s.clients.contains_key(&first) && first.starts_with(CLIENT_PREFIX));
        assert!(s.clients.contains_key(&kept) && s.grants() == 1);
    }

    #[test]
    fn ask_checks_every_field_before_the_page() {
        let d = tmp();
        let c = conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let client = reg(&mut s, &c, 1);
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
            // 로그에 남길 칸 이름이 걸린 칸이다
            assert_eq!(s.ask(&q(&pairs), &c, 1).map_err(|r| r.field), Err(k), "{k}={v}");
        }
        // 같은 칸이 두 번이면 거절
        let mut twice = base.clone();
        twice.push(("redirect_uri", CB));
        assert_eq!(s.ask(&q(&twice), &c, 1).map_err(|r| r.field), Err("redirect_uri"));
        // state 는 Gemini 처럼 1,100자 넘게 와도 받고, 한도를 넘거나 보이지 않는 글자면 거절
        let long = "A".repeat(1156);
        let pairs = with("state", &long);
        let pairs: Vec<(&str, &str)> = pairs.iter().map(|(a, b)| (*a, b.as_str())).collect();
        let id = s.ask(&q(&pairs), &c, 1).unwrap();
        assert_eq!(s.asked(&id, 1).and_then(|a| a.state.as_deref()), Some(long.as_str()));
        for bad in ["A".repeat(STATE_MAX + 1), "a\u{7f}b".to_owned()] {
            let pairs = with("state", &bad);
            let pairs: Vec<(&str, &str)> = pairs.iter().map(|(a, b)| (*a, b.as_str())).collect();
            assert_eq!(s.ask(&q(&pairs), &c, 1).map_err(|r| r.field), Err("state"));
        }
        // 기다리는 요청은 10분 뒤 없다. 거절하면 코드 없이 돌아간다
        let id = s.ask(&q(&base), &c, 100).unwrap();
        assert!(s.asked(&id, 100 + ASK_TTL - 1).is_some() && s.asked(&id, 100 + ASK_TTL).is_none());
        assert!(s.decide(&id, true, &c, 100 + ASK_TTL).is_err());
        let id = s.ask(&q(&base), &c, 100).unwrap();
        let (to, app) = s.decide(&id, false, &c, 101).unwrap();
        assert_eq!(app, CLAUDE);
        assert!(to.starts_with(&format!("{CB}?error=access_denied&iss=")), "{to}");
        assert!(s.decide(&id, true, &c, 101).is_err(), "한 번만 답한다");
    }

    #[test]
    fn code_needs_the_same_client_redirect_and_verifier() {
        let d = tmp();
        let c = conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let client = reg(&mut s, &c, 1);
        let other = reg(&mut s, &c, 1);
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
            let (to, _) = s.decide(&id, true, &c, 10).unwrap();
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
            assert_eq!(s.token(&form, None, &c, now), Err(Bad("invalid_grant")), "{who} {verifier} {now}");
            // 틀린 한 번으로 코드는 없어진다
            let form = q(&[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", CB),
                ("client_id", &client),
                ("code_verifier", VERIFIER),
            ]);
            assert_eq!(s.token(&form, None, &c, 10), Err(Bad("invalid_grant")));
        }
        assert_eq!(s.token(&q(&[("grant_type", "password"), ("client_id", &client)]), None, &c, 10), Err(Bad("unsupported_grant_type")));
        assert_eq!(
            s.token(&q(&[("grant_type", "refresh_token"), ("client_id", "emc_x"), ("refresh_token", "y")]), None, &c, 10),
            Err(Bad("invalid_client"))
        );
        assert_eq!(s.grants(), 0);
    }

    #[test]
    fn access_expires_and_refresh_rotates() {
        let d = tmp();
        let c = conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let client = reg(&mut s, &c, 1);
        let (access, refresh) = login(&mut s, &c, &client, 1000);
        assert_eq!(s.check(&access, 1000), Some(CLAUDE));
        assert!(s.check(&access, 1000 + ACCESS_TTL - 1).is_some() && s.check(&access, 1000 + ACCESS_TTL).is_none());
        assert!(s.check(&refresh, 1000).is_none() && s.check("ema_nope", 1000).is_none());
        let form = |rt: &str| q(&[("grant_type", "refresh_token"), ("refresh_token", rt), ("client_id", &client)]);
        let Value::Dict(t) = s.token(&form(&refresh), None, &c, 2000).unwrap() else { unreachable!() };
        let (a2, r2) = (text(t.get("access_token")).unwrap(), text(t.get("refresh_token")).unwrap());
        assert!(s.check(&a2, 2000).is_some() && r2 != refresh);
        // 바로 전 갱신 토큰은 2분 안에는 한 번 더 된다(답을 못 받고 다시 보낸 손님)
        let Value::Dict(t) = s.token(&form(&refresh), None, &c, 2000 + REUSE_GRACE).unwrap() else { unreachable!() };
        let r3 = text(t.get("refresh_token")).unwrap();
        // 그보다 오래된 옛 갱신 토큰이 오면 허락을 통째로 끊는다. 지금 토큰도 같이 죽는다
        assert_eq!(s.token(&form(&refresh), None, &c, 2000 + REUSE_GRACE + 1), Err(Bad("invalid_grant")));
        assert_eq!(s.grants(), 0);
        assert!(s.check(&a2, 2001).is_none());
        assert_eq!(s.token(&form(&r3), None, &c, 2200), Err(Bad("invalid_grant")));
        // 갱신 토큰은 30일 뒤 죽는다
        let (_, refresh) = login(&mut s, &c, &client, 5000);
        assert_eq!(s.token(&form(&refresh), None, &c, 5000 + REFRESH_TTL), Err(Bad("invalid_grant")));
    }

    #[test]
    fn saved_state_survives_a_restart_without_access_tokens() {
        let d = tmp();
        let c = conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let client = reg(&mut s, &c, 1);
        let (access, refresh) = login(&mut s, &c, &client, 1000);
        let (_, _) = {
            let form = q(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &client)]);
            let Value::Dict(t) = s.token(&form, None, &c, 1100).unwrap() else { unreachable!() };
            (text(t.get("access_token")).unwrap(), text(t.get("refresh_token")).unwrap())
        };
        s.save().unwrap();
        let mode = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&c.state).unwrap().permissions());
        assert_eq!(mode & 0o777, 0o600);
        let raw = std::fs::read_to_string(&c.state).unwrap();
        assert!(!raw.contains(&refresh) && !raw.contains(&access), "원문 토큰은 적지 않는다");
        let again = Store::open(c.state.clone()).unwrap();
        assert_eq!((again.clients.len(), again.grants.clone()), (s.clients.len(), s.grants.clone()));
        assert!(again.check(&access, 1001).is_none(), "접근 토큰은 다시 띄우면 없다");
        std::fs::write(&c.state, "{}").unwrap();
        assert!(Store::open(c.state.clone()).is_err());
    }

    const GEM: &str = "https://oauth-redirect.googleusercontent.com/r/user_bound_custom-mcp-example";
    const MUSE: &str = "https://muse.example/oauth/callback";

    /// claude 와 앱 둘(돌아갈 곳만 받는 gemini, 미리 등록한 손님이 있는 muse).
    fn apps_conf(dir: &std::path::Path) -> Conf {
        let mut c = conf(dir);
        c.apps.push(App {
            name: "gemini".to_owned(),
            label: "Gemini".to_owned(),
            redirects: vec![GEM.to_owned()],
            preset: None,
            rotate: false,
        });
        c.apps.push(App {
            name: "muse".to_owned(),
            label: "Muse".to_owned(),
            redirects: vec![MUSE.to_owned()],
            preset: Some(Preset { id: "muse-client-0001".to_owned(), secret: Some(sha("ems_muse-secret")) }),
            rotate: true,
        });
        c
    }

    #[test]
    fn the_redirect_picks_one_app_exactly() {
        let d = tmp();
        let c = apps_conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let body = |uris: &str| loads(&format!(r#"{{"redirect_uris":{uris}}}"#)).unwrap();
        let (_, app) = s.register(&body(&format!(r#"["{GEM}"]"#)), &c, 1).unwrap();
        assert_eq!(app, "gemini");
        // 앞부분만 같거나, 두 앱의 주소를 섞으면 받지 않는다
        for bad in [
            format!(r#"["{GEM}x"]"#),
            format!(r#"["{GEM}/"]"#),
            format!(r#"["{CB}","{GEM}"]"#),
            r#"["https://oauth-redirect.googleusercontent.com/r/"]"#.to_owned(),
        ] {
            assert_eq!(s.register(&body(&bad), &c, 1), Err(Bad("invalid_redirect_uri")), "{bad}");
        }
        // Gemini 는 구글 돌아갈 곳 여섯을 한꺼번에 보낸다. 모두 그 앱 목록 안이면 받고, 한도를 넘으면 받지 않는다
        let six: Vec<String> = ["oauth-redirect", "oauth-redirect-sandbox", "oauth-redirect-test"]
            .iter()
            .flat_map(|h| ["r", "a"].map(|k| format!("https://{h}.googleusercontent.com/{k}/user_bound_custom-mcp-example")))
            .collect();
        let mut wide = apps_conf(&d);
        wide.apps[1].redirects = six.clone();
        let list = |v: &[String]| format!("[{}]", v.iter().map(|u| format!(r#""{u}""#)).collect::<Vec<_>>().join(","));
        assert_eq!(s.register(&body(&list(&six)), &wide, 1).map(|(_, app)| app), Ok("gemini".to_owned()));
        let mut many = six.clone();
        many.extend((0..MAX_REDIRECTS - 5).map(|i| format!("{}{i}", six[0])));
        wide.apps[1].redirects = many.clone();
        assert!(many.len() > MAX_REDIRECTS);
        assert_eq!(s.register(&body(&list(&many)), &wide, 1), Err(Bad("invalid_redirect_uri")));
        // 허락 화면은 그 앱 이름을 안다. 그 앱의 주소로만 돌아간다
        let gem = reg_to(&mut s, &c, GEM, 1);
        let ask = |s: &mut Store, client: &str, cb: &str| {
            s.ask(
                &q(&[
                    ("response_type", "code"),
                    ("client_id", client),
                    ("redirect_uri", cb),
                    ("code_challenge", &s256(VERIFIER)),
                    ("code_challenge_method", "S256"),
                ]),
                &c,
                1,
            )
        };
        let id = ask(&mut s, &gem, GEM).unwrap();
        assert_eq!(s.asked(&id, 1).map(|a| a.app.as_str()), Some("gemini"));
        assert!(ask(&mut s, &gem, CB).is_err());
        let (access, _) = login_to(&mut s, &c, &gem, GEM, None, 10);
        assert_eq!(s.check(&access, 10), Some("gemini"));
        // 등록한 뒤 설정에서 그 주소를 빼면 허락 화면도 열리지 않는다
        let mut fewer = apps_conf(&d);
        fewer.apps[1].redirects = vec!["https://oauth-redirect.googleusercontent.com/r/other".to_owned()];
        let mut only = q(&[("response_type", "code"), ("client_id", &gem), ("redirect_uri", GEM)]);
        only.insert("code_challenge".to_owned(), vec![s256(VERIFIER)]);
        only.insert("code_challenge_method".to_owned(), vec!["S256".to_owned()]);
        assert!(s.ask(&only, &fewer, 1).is_err());
    }

    #[test]
    fn confidential_clients_prove_the_secret_one_way() {
        let d = tmp();
        let c = apps_conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        for method in ["client_secret_basic", "client_secret_post"] {
            let body = loads(&format!(r#"{{"redirect_uris":["{GEM}"],"token_endpoint_auth_method":"{method}"}}"#)).unwrap();
            let (Value::Dict(r), _) = s.register(&body, &c, 1).unwrap() else { unreachable!() };
            let (id, secret) = (text(r.get("client_id")).unwrap(), text(r.get("client_secret")).unwrap());
            assert!(secret.starts_with(SECRET_PREFIX) && num(r.get("client_secret_expires_at")) == Some(0));
            assert_eq!(text(r.get("token_endpoint_auth_method")).as_deref(), Some(method));
            let raw = std::fs::read_to_string(&c.state).unwrap_or_default();
            assert!(!raw.contains(&secret));
            s.save().unwrap();
            assert!(!std::fs::read_to_string(&c.state).unwrap().contains(&secret), "비밀은 sha256 만 적는다");
            // 비밀 없이, 틀린 비밀로, 두 곳에 같이 보내면 거절
            let form = |extra: &[(&str, &str)]| {
                let mut p = vec![("grant_type", "refresh_token"), ("refresh_token", "emr_x"), ("client_id", id.as_str())];
                p.extend_from_slice(extra);
                q(&p)
            };
            assert_eq!(s.token(&form(&[]), None, &c, 2), Err(Bad("invalid_client")));
            assert_eq!(s.token(&form(&[("client_secret", "ems_wrong")]), None, &c, 2), Err(Bad("invalid_client")));
            assert_eq!(s.token(&form(&[]), Some((id.as_str(), "ems_wrong")), &c, 2), Err(Bad("invalid_client")));
            assert_eq!(s.token(&form(&[("client_secret", &secret)]), Some((&id, &secret)), &c, 2), Err(Bad("invalid_request")));
            assert_eq!(s.token(&form(&[]), Some(("emc_other", &secret)), &c, 2), Err(Bad("invalid_client")));
            // 맞는 비밀이면 손님 확인은 지나고 갱신 토큰에서 걸린다
            assert_eq!(s.token(&form(&[("client_secret", &secret)]), None, &c, 2), Err(Bad("invalid_grant")));
            assert_eq!(s.token(&form(&[]), Some((&id, &secret)), &c, 2), Err(Bad("invalid_grant")));
            let (access, _) = login_to(&mut s, &c, &id, GEM, Some((&id, &secret)), 3);
            assert_eq!(s.check(&access, 3), Some("gemini"));
        }
        // 공개 손님이 비밀을 보내도 거절(비밀이 없는 손님이다)
        let open = reg_to(&mut s, &c, GEM, 1);
        let form = q(&[("grant_type", "refresh_token"), ("refresh_token", "emr_x"), ("client_id", &open), ("client_secret", "ems_x")]);
        assert_eq!(s.token(&form, None, &c, 2), Err(Bad("invalid_client")));
    }

    #[test]
    fn preset_clients_need_no_registration() {
        let d = tmp();
        let c = apps_conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let (access, refresh) = login_to(&mut s, &c, "muse-client-0001", MUSE, Some(("muse-client-0001", "ems_muse-secret")), 10);
        assert_eq!(s.check(&access, 10), Some("muse"));
        assert!(s.clients.is_empty(), "미리 등록한 손님은 저장 파일에 없다");
        let form = q(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", "muse-client-0001")]);
        assert_eq!(s.token(&form, None, &c, 11), Err(Bad("invalid_client")));
        assert!(s.token(&form, Some(("muse-client-0001", "ems_muse-secret")), &c, 11).is_ok());
        // 설정에서 그 앱을 빼면 그 손님과 허락이 없어진다
        let mut off = apps_conf(&d);
        off.apps.pop();
        assert_eq!(s.prune(&off), (0, 1));
        assert!(s.check(&access, 12).is_none());
        assert_eq!(s.token(&form, Some(("muse-client-0001", "ems_muse-secret")), &off, 12), Err(Bad("invalid_client")));
    }

    #[test]
    fn an_app_that_keeps_its_refresh_token() {
        let d = tmp();
        let c = apps_conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let gem = reg_to(&mut s, &c, GEM, 1);
        let (_, refresh) = login_to(&mut s, &c, &gem, GEM, None, 1000);
        let form = q(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &gem)]);
        // 같은 갱신 토큰을 돌려주고 기한을 늘린다. 옛 토큰 목록은 생기지 않는다
        let mut at = 1000;
        for _ in 0..3 {
            at += REFRESH_TTL - 1;
            let Value::Dict(t) = s.token(&form, None, &c, at).unwrap() else { unreachable!() };
            assert_eq!(text(t.get("refresh_token")).as_deref(), Some(refresh.as_str()));
            assert_eq!(s.check(&text(t.get("access_token")).unwrap(), at), Some("gemini"));
        }
        assert!(s.grants.iter().all(|g| g.old.is_empty()));
        assert_eq!(s.token(&form, None, &c, at + REFRESH_TTL), Err(Bad("invalid_grant")));
    }

    #[test]
    fn apps_do_not_push_out_each_others_grants() {
        let d = tmp();
        let c = apps_conf(&d);
        let mut s = Store::open(c.state.clone()).unwrap();
        let claude = reg(&mut s, &c, 1);
        let (mine, _) = login(&mut s, &c, &claude, 1);
        let gem = reg_to(&mut s, &c, GEM, 1);
        for t in 2..(2 + MAX_GRANTS as u64 + 5) {
            login_to(&mut s, &c, &gem, GEM, None, t);
        }
        assert_eq!((s.grants_of("gemini"), s.grants_of(CLAUDE)), (MAX_GRANTS, 1));
        assert_eq!(s.check(&mine, 20), Some(CLAUDE));
        // 한 앱을 끄면 그 앱 것만 지운다
        let mut off = apps_conf(&d);
        off.apps.remove(1);
        assert_eq!(s.prune(&off), (1, MAX_GRANTS));
        assert_eq!(s.check(&mine, 20), Some(CLAUDE));
        assert_eq!(s.prune(&off), (0, 0));
    }

    #[test]
    fn version_one_files_belong_to_claude() {
        let d = tmp();
        let c = apps_conf(&d);
        let v1 = r#"{"v":1,"clients":[{"id":"emc_old","redirects":["https://claude.ai/api/mcp/auth_callback"],"created":1,"used":2}],"grants":[{"id":"g1","client":"emc_old","created":1,"refresh":"00","refresh_exp":99,"old_sha":[],"old_at":[]}]}"#;
        std::fs::write(&c.state, v1).unwrap();
        let mut s = Store::open(c.state.clone()).unwrap();
        assert_eq!((s.clients["emc_old"].app.as_str(), s.grants[0].app.as_str()), (CLAUDE, CLAUDE));
        assert_eq!(s.prune(&c), (0, 0));
        s.save().unwrap();
        let raw = std::fs::read_to_string(&c.state).unwrap();
        assert!(raw.starts_with(r#"{"v": 2,"#), "{raw}");
        // 판 2 에서 앱 칸이 빠지면 틀린 파일이다
        std::fs::write(&c.state, v1.replace(r#""v":1"#, r#""v":2"#)).unwrap();
        assert!(Store::open(c.state.clone()).is_err());
        assert!(new_value(SECRET_PREFIX).is_some_and(|(v, h)| v.len() == 68 && sha(&v) == h));
    }
}
