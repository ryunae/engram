//! 설정 파일(`config/engram.toml`)의 `[web]` 칸과 함께 쓰는 윗칸 값. 개인 값(주소, 이름, 시간대)은 모두 여기서만 온다.
//! 코드에는 기본값으로 개인 값을 두지 않는다. 시간대는 비우면 이 기계의 시간대다.

use std::collections::{BTreeMap, HashSet};

use jiff::tz::TimeZone;
use toml::{Table, Value};

/// 새 화면이 기본으로 듣는 곳. 옛 화면(8766)·API(8765)·serve(8769)·공유(8770)·MCP(8771)와 겹치지 않는다.
pub const DEFAULT_URL: &str = "http://127.0.0.1:8772";

/// 봇 표시. 봇은 색을 쓰지 않고 배지 모양으로 가른다(`icons.svg` 의 `b-*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Tidy,
    Code,
    Grok,
    Ledger,
    /// 모르는 봇. 둥근 네모에 이름 첫 글자.
    Letter(char),
}

#[derive(Clone, Debug)]
pub struct Bot {
    pub name: String,
    pub badge: Badge,
    /// `role`. 봇 화면에 적는 하는 일 한 줄(60자까지). 없으면 비운다.
    pub role: Option<String>,
}

/// 봇 화면 맨 아래에 보이는 모듈 하나. 모듈이 있는지는 설정 파일(`[modules] enabled`)이 정한다.
/// 바깥 연결(`engram_core::module::Module::door`, 론도)은 켜져 있으면 그 화면에서 주인이 열고 닫는다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleLine {
    pub name: &'static str,
    pub title: &'static str,
    pub on: bool,
    /// 바깥 연결이면 그 API 머리(`/rondo`). 상태는 `GET <머리>`, 바꾸기는 `POST <머리>/switch` 다.
    pub door: Option<&'static str>,
}

/// 하는 일 한 줄의 끝.
pub const ROLE_MAX: usize = 60;

#[derive(Clone, Debug)]
pub struct Config {
    /// `engram_url`. API 주소(127.0.0.1).
    pub api_url: String,
    /// `[web] url` 의 포트. 듣는 곳은 언제나 127.0.0.1 이다.
    pub port: u16,
    /// `[web] serve_port`. `tailscale serve`(HTTPS) 뒤의 127.0.0.1 문. 없으면 끈다.
    pub serve_port: Option<u16>,
    /// `engram_allowed_hosts`. serve 문이 받는 Host 이름(소문자).
    pub allowed: HashSet<String>,
    /// `owner_actor`. 사람 이름표.
    pub owner: Option<String>,
    /// `token_dir`. 주인 토큰 파일이 있는 폴더.
    pub token_dir: Option<String>,
    pub tz: TimeZone,
    /// 화면과 .json 에 적는 시간대 이름.
    pub tz_name: String,
    /// `[web] old_url`. 아직 옮기지 않은 화면을 여는 옛 화면 주소. 비면 잇지 않는다.
    pub old_url: Option<String>,
    /// `[web.bots."이름표"]`. 이름과 배지.
    pub bots: BTreeMap<String, Bot>,
    /// `[web] human_devices`. 사람 기기의 Tailscale StableID. serve 문으로 온 기기가 여기 있으면 사람으로 보고 쓰기를 연다.
    /// 봇이 도는 맥(이 맥)은 넣지 않는다. 비면 아무 기기도 쓰지 못한다.
    pub human_devices: Vec<String>,
    /// `[web] seat_key`. 맥미니 화면 승인(자리 쿠키)의 서명 열쇠 파일. 비면 승인을 끈다. 토큰 폴더에 두지 않는다.
    pub seat_key: Option<String>,
    /// `[web] tailscale_bin`, 없으면 `[status] tailscale_bin`, 그것도 없으면 `tailscale`. 기기를 물을 때(`tailscale whois`) 쓴다.
    pub tailscale_bin: String,
    /// `[modules] enabled` 를 API 와 같은 규칙(`engram_core::module`)으로 읽은 것. 차례는 모듈 목록 차례다.
    pub modules: Vec<ModuleLine>,
    /// `[paths] state_dir`(옛 화면과 같은 폴더). 새 화면을 연 기록(`opens::FILE`)을 여기 적는다. 없으면 적지 않는다.
    pub state_dir: Option<std::path::PathBuf>,
    /// `[db] name`. 장애 띠가 백업 기록(`last-dump-<이름>.json`)을 찾는 이름이다. DB 에 붙는 데는 쓰지 않는다.
    pub db_name: Option<String>,
}

fn text<'a>(t: &'a Table, key: &str) -> Result<Option<&'a str>, String> {
    match t.get(key) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(format!("{key} 는 글자여야 함")),
    }
}

/// `http://127.0.0.1:포트` 만 받는다. 새 화면은 바깥 주소에 직접 묶지 않는다.
pub fn loopback_port(url: &str) -> Result<u16, String> {
    let rest = url.strip_prefix("http://127.0.0.1:").ok_or_else(|| format!("{url}: http://127.0.0.1:포트 만 받음"))?;
    let rest = rest.trim_end_matches('/');
    rest.parse::<u16>().ok().filter(|p| *p > 0).ok_or_else(|| format!("{url}: 포트가 틀림"))
}

fn badge_of(name: &str, actor: &str) -> Result<Badge, String> {
    Ok(match name {
        "tidy" => Badge::Tidy,
        "code" => Badge::Code,
        "grok" => Badge::Grok,
        "ledger" => Badge::Ledger,
        "letter" => Badge::Letter(first_letter(actor)),
        other => return Err(format!("web.bots.{actor}.badge: {other} 는 모름(tidy, code, grok, ledger, letter)")),
    })
}

fn first_letter(actor: &str) -> char {
    actor.chars().find(|c| c.is_alphanumeric()).map_or('?', |c| c.to_ascii_uppercase())
}

/// 설정에 없는 봇의 배지. 코딩 도구 이름표는 코드 배지, 그 밖은 첫 글자 배지다.
pub fn default_badge(actor: &str) -> Badge {
    match actor {
        "claude-code" | "codex" | "cursor" | "grok-build" => Badge::Code,
        "grokbot" => Badge::Grok,
        _ => Badge::Letter(first_letter(actor)),
    }
}

impl Config {
    pub fn from_table(raw: &Table) -> Result<Config, String> {
        let empty = Table::new();
        let web = match raw.get("web") {
            None => &empty,
            Some(Value::Table(t)) => t,
            Some(_) => return Err("[web] 은 표여야 함".into()),
        };
        let api_url = text(raw, "engram_url")?.unwrap_or("http://127.0.0.1:8765").to_owned();
        let port = loopback_port(text(web, "url")?.unwrap_or(DEFAULT_URL))?;
        let serve_port = match web.get("serve_port") {
            None => None,
            Some(Value::Integer(n)) => Some(u16::try_from(*n).ok().filter(|p| *p > 0).ok_or("web.serve_port 가 틀림")?),
            Some(_) => return Err("web.serve_port 는 수여야 함".into()),
        };
        if serve_port == Some(port) {
            return Err("web.serve_port 가 web.url 의 포트와 같음".into());
        }
        let allowed = match raw.get("engram_allowed_hosts") {
            None => HashSet::new(),
            Some(Value::Array(a)) => a
                .iter()
                .map(|h| h.as_str().map(str::to_lowercase).ok_or_else(|| "engram_allowed_hosts 는 글자 목록이어야 함".to_owned()))
                .collect::<Result<_, _>>()?,
            Some(_) => return Err("engram_allowed_hosts 는 목록이어야 함".into()),
        };
        let owner = text(raw, "owner_actor")?.filter(|s| !s.is_empty()).map(str::to_owned);
        let token_dir = text(raw, "token_dir")?.filter(|s| !s.is_empty()).map(str::to_owned);
        let (tz, tz_name) = match text(web, "time_zone")?.filter(|s| !s.is_empty()) {
            Some(name) => (TimeZone::get(name).map_err(|e| format!("web.time_zone {name}: {e}"))?, name.to_owned()),
            None => {
                let tz = TimeZone::system();
                let name = tz.iana_name().unwrap_or("UTC").to_owned();
                (tz, name)
            }
        };
        let old_url = text(web, "old_url")?.filter(|s| !s.is_empty()).map(str::to_owned);
        if let Some(u) = &old_url
            && !(u.starts_with("http://") || u.starts_with("https://"))
        {
            return Err("web.old_url 은 http(s):// 로 시작해야 함".into());
        }
        let mut bots = BTreeMap::new();
        match web.get("bots") {
            None => {}
            Some(Value::Table(t)) => {
                for (actor, v) in t {
                    let Value::Table(b) = v else { return Err(format!("web.bots.{actor} 는 표여야 함")) };
                    let name = text(b, "name")?.filter(|s| !s.is_empty()).unwrap_or(actor).to_owned();
                    let badge = match text(b, "badge")? {
                        Some(n) => badge_of(n, actor)?,
                        None => default_badge(actor),
                    };
                    let role = text(b, "role")?.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
                    if role.as_ref().is_some_and(|r| r.chars().count() > ROLE_MAX) {
                        return Err(format!("web.bots.{actor}.role 은 {ROLE_MAX}자까지"));
                    }
                    bots.insert(actor.clone(), Bot { name, badge, role });
                }
            }
            Some(_) => return Err("web.bots 는 표여야 함".into()),
        }
        let human_devices = match web.get("human_devices") {
            None => Vec::new(),
            Some(Value::Array(a)) => a
                .iter()
                .map(|d| {
                    d.as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .ok_or_else(|| "web.human_devices 는 StableID 글자 목록이어야 함".to_owned())
                })
                .collect::<Result<_, _>>()?,
            Some(_) => return Err("web.human_devices 는 목록이어야 함".into()),
        };
        let status = match raw.get("status") {
            Some(Value::Table(t)) => Some(t),
            _ => None,
        };
        let tailscale_bin = match text(web, "tailscale_bin")?.filter(|s| !s.is_empty()) {
            Some(b) => b.to_owned(),
            None => status
                .and_then(|t| t.get("tailscale_bin"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("tailscale")
                .to_owned(),
        };
        let seat_key = text(web, "seat_key")?.filter(|s| !s.is_empty()).map(str::to_owned);
        if let (Some(k), Some(t)) = (&seat_key, &token_dir)
            && std::path::Path::new(k).parent() == Some(std::path::Path::new(t.trim_end_matches('/')))
        {
            // API 가 토큰 폴더의 파일을 토큰으로 읽을 수 있다. 서명 열쇠가 토큰으로 쓰이지 않게 막는다
            return Err("web.seat_key 는 token_dir 밖에 두어야 함".into());
        }
        let state_dir = match raw.get("paths") {
            None => None,
            Some(Value::Table(p)) => text(p, "state_dir")?.filter(|s| !s.is_empty()).map(engram_core::expand),
            Some(_) => return Err("[paths] 는 표여야 함".into()),
        };
        let db_name = match raw.get("db") {
            None => None,
            Some(Value::Table(d)) => text(d, "name")?.filter(|s| !s.is_empty()).map(str::to_owned),
            Some(_) => return Err("[db] 는 표여야 함".into()),
        };
        let (on, _) = engram_core::module::Modules::from_config(raw);
        let modules = engram_core::module::ALL
            .iter()
            .map(|m| ModuleLine {
                name: m.name(),
                title: m.title(),
                on: on.is_on(m.name()),
                door: m.door().then(|| m.api().first().copied()).flatten(),
            })
            .collect();
        Ok(Config {
            api_url,
            port,
            serve_port,
            allowed,
            owner,
            token_dir,
            tz,
            tz_name,
            old_url,
            bots,
            human_devices,
            tailscale_bin,
            seat_key,
            modules,
            state_dir,
            db_name,
        })
    }

    /// 이름표가 사람인가. 주인 이름표가 없으면 아무도 사람이 아니다(모두 봇으로 그린다).
    pub fn is_owner(&self, actor: &str) -> bool {
        self.owner.as_deref() == Some(actor)
    }

    pub fn bot(&self, actor: &str) -> Bot {
        self.bots.get(actor).cloned().unwrap_or_else(|| Bot { name: actor.to_owned(), badge: default_badge(actor), role: None })
    }

    /// 주인 토큰: `token_dir/<owner_actor>` 첫 줄. 옛 화면과 같은 파일이다. 부를 때마다 읽어 토큰을 바꿔도 다시 띄우지 않아도 된다.
    pub fn owner_token(&self) -> Option<String> {
        let dir = self.token_dir.as_deref()?;
        let owner = self.owner.as_deref()?;
        if owner.starts_with('.') || owner.contains(['/', '\\', '\0']) {
            return None;
        }
        let text = std::fs::read_to_string(engram_core::expand(dir).join(owner)).ok()?;
        text.lines().next().map(|l| l.trim().to_owned()).filter(|t| !t.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(text: &str) -> Result<Config, String> {
        Config::from_table(&text.parse::<Table>().unwrap())
    }

    #[test]
    fn defaults_hold_no_personal_values() {
        let c = cfg("").unwrap();
        assert_eq!((c.port, c.serve_port, c.owner.as_deref(), c.old_url.as_deref()), (8772, None, None, None));
        assert!(c.allowed.is_empty() && c.bots.is_empty() && c.human_devices.is_empty());
        assert_eq!(c.tailscale_bin, "tailscale");
        assert_eq!(c.state_dir, None);
        let c = cfg("[paths]\nstate_dir = \"/srv/state\"\n[db]\nname = \"kb\"").unwrap();
        assert_eq!(c.state_dir.as_deref(), Some(std::path::Path::new("/srv/state")));
        assert_eq!(c.db_name.as_deref(), Some("kb"));
    }

    #[test]
    fn human_devices_and_tailscale_bin() {
        let c = cfg("[status]\ntailscale_bin = \"/opt/ts\"\n[web]\nhuman_devices = [\"nA\", \"nB\"]").unwrap();
        assert_eq!((c.human_devices.as_slice(), c.tailscale_bin.as_str()), (["nA".to_owned(), "nB".to_owned()].as_slice(), "/opt/ts"));
        assert_eq!(c.seat_key, None);
        let c = cfg("[web]\nseat_key = \"/srv/state/web-seat.key\"").unwrap();
        assert_eq!(c.seat_key.as_deref(), Some("/srv/state/web-seat.key"));
        assert!(cfg("token_dir = \"/srv/tokens\"\n[web]\nseat_key = \"/srv/tokens/web-seat.key\"").is_err(), "토큰 폴더 안은 안 된다");
        let c = cfg("[status]\ntailscale_bin = \"/opt/ts\"\n[web]\ntailscale_bin = \"/opt/web-ts\"").unwrap();
        assert_eq!(c.tailscale_bin, "/opt/web-ts");
        assert!(cfg("[web]\nhuman_devices = [\"\"]").is_err());
        assert!(cfg("[web]\nhuman_devices = \"nA\"").is_err());
    }

    #[test]
    fn reads_web_table() {
        let c = cfg(r#"
engram_url = "http://127.0.0.1:9000"
engram_allowed_hosts = ["Mac.Example"]
owner_actor = "me"
[web]
url = "http://127.0.0.1:9001"
serve_port = 9002
time_zone = "Asia/Seoul"
old_url = "https://mac.example:8769"
[web.bots.helper]
name = "도우미"
badge = "tidy"
role = "메모를 정리하고 태그를 붙여요"
[web.bots.odd]
[modules]
enabled = ["work"]
"#)
        .unwrap();
        assert_eq!((c.api_url.as_str(), c.port, c.serve_port), ("http://127.0.0.1:9000", 9001, Some(9002)));
        assert!(c.allowed.contains("mac.example"));
        assert_eq!(c.tz_name, "Asia/Seoul");
        assert_eq!(c.bot("helper").badge, Badge::Tidy);
        assert_eq!(c.bot("helper").name, "도우미");
        assert_eq!(c.bot("helper").role.as_deref(), Some("메모를 정리하고 태그를 붙여요"));
        assert_eq!(c.bot("odd").role, None);
        let on: Vec<(&str, bool)> = c.modules.iter().map(|m| (m.name, m.on)).collect();
        assert_eq!(
            on,
            [
                ("manuscript", false),
                ("work", true),
                ("agent", false),
                ("ledger", false),
                ("rondo", false),
                ("libretto", false),
                ("pm", false)
            ]
        );
        let doors: Vec<(&str, &str)> = c.modules.iter().filter_map(|m| Some((m.name, m.door?))).collect();
        assert_eq!(
            doors,
            [("rondo", "/rondo"), ("libretto", "/libretto"), ("pm", "/pm")],
            "바깥 연결은 론도와 리베레토와 PM, 상태는 그 API 머리로 읽는다"
        );
        assert!(cfg("").unwrap().modules.iter().all(|m| m.on), "칸이 없으면 모두 켜진다");
        assert_eq!(c.bot("odd").badge, Badge::Letter('O'));
        assert_eq!(c.bot("claude-code").badge, Badge::Code);
        assert!(c.is_owner("me") && !c.is_owner("helper"));
    }

    #[test]
    fn refuses_outside_addresses_and_bad_values() {
        assert!(cfg("[web]\nurl = \"http://0.0.0.0:8772\"").is_err());
        assert!(cfg("[web]\nurl = \"http://127.0.0.1:0\"").is_err());
        assert!(cfg("[web]\nserve_port = 8772").is_err());
        assert!(cfg("[web]\ntime_zone = \"Nowhere/City\"").is_err());
        assert!(cfg("[web]\nold_url = \"javascript:alert(1)\"").is_err());
        assert!(cfg("[web.bots.x]\nbadge = \"star\"").is_err());
        assert!(cfg(&format!("[web.bots.x]\nrole = \"{}\"", "가".repeat(61))).is_err());
    }
}
