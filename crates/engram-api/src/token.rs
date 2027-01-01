//! 봇 토큰(마이그레이션 077, 함수 `auth.token_use`). 보안 경계라 혼자 고치지 않는다.
//!
//! `Authorization: Bearer egt_<64자 16진수>` 가 오면 DB 에 원문의 sha256 만 보내 확인한다. 틀리거나 끊긴 토큰은 401 이다.
//! 토큰이 있으면 쓰기의 actor 는 토큰의 actor 다. 본문 actor 는 비거나 같아야 하고 다르면 403 이다.
//! 토큰이 없으면 지금처럼 본문 actor 를 받는다. 설정 `engram_require_token = true` 면 토큰 없는 쓰기는 401 이다.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

use axum::http::HeaderMap;
use axum::http::header::AUTHORIZATION;
use engram_core::json::Value;
use engram_core::pg::lit_str;
use sha2::{Digest, Sha256};

use crate::App;
use crate::fail::{D, Fail, reject};

pub const PREFIX: &str = "egt_";

pub enum Bearer {
    None,
    Bad,
    /// 원문의 sha256 16진수.
    Sha(String),
}

/// 머리글의 토큰. 모양이 틀리면 `Bad` 다(DB 에 가지 않는다).
pub fn bearer(headers: &HeaderMap) -> Bearer {
    let Some(v) = headers.get(AUTHORIZATION) else { return Bearer::None };
    let Ok(v) = v.to_str() else { return Bearer::Bad };
    let Some(raw) = v.strip_prefix("Bearer ") else { return Bearer::Bad };
    if !well_formed(raw) {
        return Bearer::Bad;
    }
    Bearer::Sha(sha_hex(raw))
}

/// `egt_` 뒤 소문자 16진수 64자.
pub fn well_formed(raw: &str) -> bool {
    raw.strip_prefix(PREFIX).is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

pub fn sha_hex(raw: &str) -> String {
    Sha256::digest(raw.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

pub struct Who {
    pub actor: String,
    pub scopes: Vec<String>,
}

impl Who {
    /// 바깥 읽기 문의 토큰. remote 가 들어 있으면 다른 범위가 같이 있어도 remote 로만 다룬다
    /// (잘못 만든 토큰이 거르지 않은 길로 넓게 열리지 않게).
    pub fn remote(&self) -> bool {
        self.scopes.iter().any(|s| s == "remote")
    }

    /// 론도 토큰. rondo 가 들어 있으면 다른 범위가 같이 있어도 rondo 로만 다룬다(remote 와 같은 까닭).
    /// remote 도 같이 있으면 remote 가 먼저다(둘 다 좁은 길이라 어느 쪽이든 넓게 열리지 않는다).
    pub fn rondo(&self) -> bool {
        !self.remote() && self.scopes.iter().any(|s| s == "rondo")
    }

    /// PM 토큰. pm 이 들어 있으면 다른 범위가 같이 있어도 pm 으로만 다룬다(remote 와 같은 까닭). remote, rondo 가 먼저다.
    pub fn pm(&self) -> bool {
        !self.remote() && !self.rondo() && self.scopes.iter().any(|s| s == "pm")
    }
}

/// 론도 토큰에 열리는 요청. GET 이고 경로가 글자 그대로 [`RONDO_GETS`](engram_core::module::RONDO_GETS) 중 하나다.
/// 그 밖은 모두 403 token_scope 다. 연결이 닫혀 있는지는 `http::serve` 가 그다음에 본다(404 connection_off).
pub fn rondo_route(method: &str, path: &str) -> bool {
    method == "GET" && engram_core::module::RONDO_GETS.contains(&path)
}

/// PM 토큰에 열리는 요청. GET 은 [`PM_GETS`](engram_core::module::PM_GETS) 세 길, POST 는 [`PM_RECORD`](engram_core::module::PM_RECORD)
/// 하나다. 그 밖은 모두 403 token_scope 다. 연결이 닫혀 있는지는 `http::serve` 가 그다음에 본다(404 connection_off).
pub fn pm_route(method: &str, path: &str) -> bool {
    match method {
        "GET" => engram_core::module::PM_GETS.contains(&path),
        "POST" => path == engram_core::module::PM_RECORD,
        _ => false,
    }
}

/// PM 연결이 열려 있어야 하는 요청. PM 토큰의 것은 모두, 그리고 누가 부르든 기록 남기기다. 주인의 읽기는 닫혀 있어도 된다
/// (열기 전에 무엇이 갈지 본다).
pub fn pm_needs_door(pm: bool, path: &str) -> bool {
    pm || path == engram_core::module::PM_RECORD
}

/// remote 토큰에 열리는 요청. GET 이고 경로가 글자 그대로 [`REMOTE_GETS`] 중 하나다. 그 밖은 모두 403 token_scope 다.
/// 열린 경로의 거르기는 `http::serve` 가 경로마다 따로 부른다(`find_items` 의 hide, `item_remote`, `health_remote`, `agenda`·`todos`·`brief` 의 remote, `work_remote`).
pub fn remote_route(method: &str, path: &str) -> bool {
    method == "GET" && engram_core::module::REMOTE_GETS.contains(&path)
}

/// 경로가 요구하는 범위. 읽기는 그 경로의 모듈이 정하고(`Module::read_scope`, 기본 read), 쓰기도 모듈이 정한다
/// (`Module::work_write`, 작업판 쓰기와 원고 제안·지적은 work). 코어 읽기는 read, 코어 쓰기는 write 다.
pub fn need(method: &str, path: &str) -> &'static str {
    match method {
        "GET" => engram_core::module::read_scope(path),
        _ => engram_core::module::write_scope(path),
    }
}

/// owner 는 모든 범위를, write 는 work 와 meal 을, ledger_owner 는 ledger 를 품는다. 그 밖의 모듈 전용 범위는 owner 말고는 아무것도 품지 않는다.
/// write 가 meal(식단 넣기)을 품는 것은 write 가 `POST /daily` 로 같은 칸을 이미 바꿀 수 있어서다.
pub fn allows(scopes: &[String], need: &str) -> bool {
    let has = |s: &str| scopes.iter().any(|x| x == s);
    has("owner") || has(need) || (matches!(need, "work" | "meal") && has("write")) || (need == "ledger" && has("ledger_owner"))
}

/// 범위 검사. 토큰이 있으면 그 범위가 `need` 를 품어야 하고(403 token_scope), 없으면 모듈 전용 범위(ledger·owner)만
/// 401 token_required 다. 강제(`engram_require_token`)를 끈 채로도 토큰 없는 요청이 장부를 보지 못하게 한다.
pub fn check(who: Option<&Who>, need: &str) -> Result<(), Fail> {
    match who {
        Some(w) if !allows(&w.scopes, need) => Err(reject("token_scope")),
        None if engram_core::module::needs_token(need) => Err(reject("token_required")),
        _ => Ok(()),
    }
}

/// 없거나 false 면 끈다. 칸이 있는데 참·거짓이 아니면 켠 것으로 본다(잘못 적은 값으로 열리지 않게).
pub fn required(raw: &toml::Table) -> bool {
    raw.get("engram_require_token").is_some_and(|v| v.as_bool() != Some(false))
}

/// 토큰 없는 쓰기를 `(경로, actor)` 마다 처음 한 번만 적는다. 강제 전에 빠뜨린 호출자를 찾는 용도다.
pub fn note_missing(path: &str, d: &D) {
    static SEEN: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
    let actor = match d.get("actor") {
        Some(Value::Str(a)) => a.as_str(),
        _ => "-",
    };
    let key = format!("{path} {actor}");
    let Ok(mut seen) = SEEN.lock() else { return };
    if seen.len() < 1000 && seen.insert(key.clone()) {
        say!("no_token {key}");
    }
}

/// 토큰의 actor 를 본문에 넣는다. 본문 actor 가 다르면 거절이다.
pub fn stamp(who: &Who, d: &mut D) -> Result<(), Fail> {
    match d.get("actor") {
        None => {}
        Some(Value::Str(a)) if *a == who.actor => {}
        Some(_) => return Err(reject("actor_mismatch")),
    }
    d.insert("actor".to_owned(), Value::str(&who.actor));
    Ok(())
}

/// 파일을 꽂은 모듈(core.file_pins.owner)이 요구하는 읽기 범위. 모르는 이름이면 owner 로 본다.
fn pin_scope(owner: &str) -> &'static str {
    match engram_core::module::ALL.iter().find(|m| m.name() == owner) {
        Some(m) => m.api().first().map_or("owner", |head| m.read_scope(head)),
        None => "owner",
    }
}

impl App {
    /// 이 파일을 내려받는 데 더 필요한 범위. 꽂은 모듈이 없으면 빈 목록이다.
    pub async fn pinned_scopes(&self, file_id: i64) -> Result<Vec<&'static str>, Fail> {
        let out = self
            .sj(&format!("select coalesce(jsonb_agg(owner order by owner), '[]') from core.file_pins where file_id = {file_id}"))
            .await?;
        let Value::List(owners) = out else { return Err(Fail::Crash("TypeError: file_pins")) };
        Ok(owners.iter().map(|o| if let Value::Str(o) = o { pin_scope(o) } else { "owner" }).collect())
    }

    /// 살아 있는 토큰이면 `Some`. 없거나 끊기거나 지난 토큰은 `None`.
    pub async fn token(&self, sha: &str) -> Result<Option<Who>, Fail> {
        let out = self.sj(&format!("select coalesce(auth.token_use({}), 'null'::jsonb)", lit_str(sha))).await?;
        let Value::Dict(m) = out else { return Ok(None) };
        let (Some(Value::Str(actor)), Some(Value::List(scopes))) = (m.get("actor"), m.get("scopes")) else {
            return Err(Fail::Crash("TypeError: token_use"));
        };
        let scopes = scopes.iter().filter_map(|s| if let Value::Str(s) = s { Some(s.clone()) } else { None }).collect();
        Ok(Some(Who { actor: actor.clone(), scopes }))
    }
}

/// 경로표 소스에서 길을 뽑는 시험 도우미. 통합 시험(`tests/common/routes.rs`)과 같은 파일이다.
#[cfg(test)]
#[path = "../tests/common/routes.rs"]
mod source_routes;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes() {
        let good = format!("{PREFIX}{}", "a1".repeat(32));
        assert!(well_formed(&good));
        assert!(!well_formed(&good.to_uppercase()));
        assert!(!well_formed(&good[..good.len() - 1]));
        assert!(!well_formed(&format!("{good}0")));
        assert!(!well_formed(&"a1".repeat(32)));
        assert_eq!(sha_hex("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn scopes() {
        let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(need("GET", "/work"), "read");
        assert_eq!(need("POST", "/work/post"), "work");
        assert_eq!(need("POST", "/capture"), "write");
        assert_eq!(need("POST", "/ms/proposal"), "work");
        assert_eq!(need("POST", "/ms/findings"), "work");
        assert_eq!(need("POST", "/ms/proposal/accept"), "write");
        assert_eq!(need("POST", "/ms/proposal/reject"), "write");
        assert_eq!(need("POST", "/ms/finding/set"), "write");
        assert_eq!(need("POST", "/ms/add"), "write");
        assert!(allows(&s(&["read", "work"]), "work"));
        assert!(!allows(&s(&["read", "work"]), "write"));
        assert!(allows(&s(&["write"]), "work"));
        assert!(!allows(&s(&["work"]), "read"));
        assert!(allows(&s(&["owner"]), "write"));
        // 모듈 전용 범위: write·read 는 ledger 를 품지 않고 owner 만 품는다. ledger 는 read 를 품지 않는다
        assert!(!allows(&s(&["read", "work", "write"]), "ledger"));
        assert!(allows(&s(&["owner"]), "ledger"));
        assert!(allows(&s(&["read", "ledger"]), "ledger"));
        assert!(!allows(&s(&["ledger"]), "read"));
        // 식단 넣기: meal 은 그것 하나만, write·owner 가 품고 work·read 는 품지 않는다. meal 은 다른 것을 품지 않는다
        assert_eq!(need("POST", "/meal"), "meal");
        assert!(allows(&s(&["work", "meal"]), "meal") && allows(&s(&["write"]), "meal") && allows(&s(&["owner"]), "meal"));
        assert!(!allows(&s(&["read", "work"]), "meal") && !allows(&s(&["ledger_inbox"]), "meal"));
        assert!(!allows(&s(&["meal"]), "work") && !allows(&s(&["meal"]), "write") && !allows(&s(&["meal"]), "ledger_inbox"));
    }

    /// remote 는 일곱 GET 경로만 열리고, 아무 범위도 품지 않고, 섞여 있어도 remote 다.
    #[test]
    fn remote_is_narrow() {
        let who = |v: &[&str]| Who { actor: "bot".into(), scopes: v.iter().map(|x| (*x).to_owned()).collect() };
        for p in &source_routes::gets() {
            assert_eq!(
                remote_route("GET", p),
                ["/find", "/item", "/health", "/agenda", "/todos", "/brief", "/work"].contains(&p.as_str()),
                "{p}"
            );
        }
        for p in ["/find", "/item", "/health", "/agenda", "/todos", "/brief", "/work", "/work/add", "/capture"] {
            assert!(!remote_route("POST", p) && !remote_route("PUT", p), "{p}");
        }
        assert!(!remote_route("GET", "/item/") && !remote_route("GET", "/find/x") && !remote_route("GET", "/work/start"));
        assert!(who(&["remote"]).remote() && who(&["read", "remote"]).remote() && !who(&["read", "work"]).remote());
        for need in ["read", "work", "write", "owner", "ledger"] {
            assert!(!allows(&who(&["remote"]).scopes, need), "{need}");
        }
        assert!(engram_core::module::needs_token("remote"));
    }

    /// rondo 는 두 GET 경로만 열리고, 아무 범위도 품지 않고, 섞여 있어도 rondo 다. remote 가 같이 있으면 remote 다.
    #[test]
    fn rondo_is_narrow() {
        let who = |v: &[&str]| Who { actor: "rondo".into(), scopes: v.iter().map(|x| (*x).to_owned()).collect() };
        for p in &source_routes::gets() {
            assert_eq!(rondo_route("GET", p), ["/brief", "/memories"].contains(&p.as_str()), "{p}");
        }
        for p in ["/brief", "/memories", "/rondo", "/rondo/switch"] {
            assert!(!rondo_route("POST", p) && !rondo_route("PUT", p), "{p}");
        }
        assert!(!rondo_route("GET", "/rondo") && !rondo_route("GET", "/brief/reads") && !rondo_route("GET", "/memories/"));
        assert!(who(&["rondo"]).rondo() && who(&["read", "rondo", "write"]).rondo() && !who(&["read"]).rondo());
        assert!(!who(&["remote", "rondo"]).rondo() && who(&["remote", "rondo"]).remote());
        for need in ["read", "work", "write", "owner", "ledger"] {
            assert!(!allows(&who(&["rondo"]).scopes, need), "{need}");
        }
        assert!(engram_core::module::needs_token("rondo"));
    }

    /// pm 은 세 GET 과 POST 하나만 열리고, 아무 범위도 품지 않고, 섞여 있어도 pm 이다. remote 나 rondo 가 같이 있으면 그쪽이다.
    #[test]
    fn pm_is_narrow() {
        let who = |v: &[&str]| Who { actor: "pm".into(), scopes: v.iter().map(|x| (*x).to_owned()).collect() };
        for (m, p) in &source_routes::routes() {
            let open = [("GET", "/pm/projects"), ("GET", "/pm/project"), ("GET", "/pm/timeline"), ("POST", "/pm/record")];
            assert_eq!(pm_route(m, p), open.contains(&(m.as_str(), p.as_str())), "{m} {p}");
        }
        assert!(!pm_route("PUT", "/pm/record") && !pm_route("GET", "/pm/record") && !pm_route("GET", "/pm/projects/"));
        assert!(who(&["pm"]).pm() && who(&["read", "pm", "owner"]).pm() && !who(&["read", "owner"]).pm());
        assert!(!who(&["remote", "pm"]).pm() && !who(&["rondo", "pm"]).pm());
        for need in ["read", "work", "write", "owner", "ledger"] {
            assert!(!allows(&who(&["pm"]).scopes, need), "{need}");
        }
        assert!(pm_needs_door(true, "/pm/projects") && pm_needs_door(false, "/pm/record") && !pm_needs_door(false, "/pm/projects"));
    }

    /// read·work 토큰 봇이 하던 읽기는 그대로 된다. 경로표 소스의 GET 경로 가운데 주인·장부·연결 길 밖의 전부이고,
    /// 그 안쪽 길은 read 가 아니다. 새 GET 길은 저절로 이 시험에 들어온다.
    #[test]
    fn bot_reads_unchanged() {
        let bot = ["read".to_owned(), "work".to_owned()];
        let reads = source_routes::bot_gets();
        assert!(reads.iter().any(|p| p == "/type/items") && !reads.iter().any(|p| p == "/shares"), "{reads:?}");
        for p in &reads {
            assert_eq!(need("GET", p), "read", "{p}");
            assert!(allows(&bot, need("GET", p)), "{p}");
        }
        for p in source_routes::gets().iter().filter(|p| !reads.contains(p)) {
            assert_ne!(need("GET", p), "read", "{p}");
        }
    }

    #[test]
    fn pins_ask_for_the_module_scope() {
        assert_eq!(pin_scope("ledger"), "ledger");
        assert_eq!(pin_scope("work"), "read");
        assert_eq!(pin_scope("nope"), "owner");
        let bot = Who { actor: "bot".into(), scopes: vec!["read".into(), "work".into()] };
        assert!(matches!(check(Some(&bot), "ledger"), Err(Fail::Reject(r, _)) if r == "token_scope"));
        assert!(matches!(check(None, "ledger"), Err(Fail::Reject(r, _)) if r == "token_required"));
        assert!(check(None, "read").is_ok());
        let me = Who { actor: "user".into(), scopes: vec!["owner".into()] };
        assert!(check(Some(&me), "ledger").is_ok());
    }

    #[test]
    fn require_flag() {
        let t = |s: &str| toml::from_str::<toml::Table>(s).unwrap();
        assert!(!required(&t("")));
        assert!(!required(&t("engram_require_token = false")));
        assert!(required(&t("engram_require_token = true")));
        assert!(required(&t("engram_require_token = \"no\"")));
    }
}
