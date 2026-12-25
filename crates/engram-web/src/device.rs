//! serve 문으로 온 기기가 사람 기기인지 본다. `tailscale whois --json <주소>` 의 StableID 가 `[web] human_devices` 에 있으면 사람이다.
//! 옛 화면의 기기 확인(`engram-statuspage` 의 `edits::device`)과 같은 방법이고 목록만 따로다. 옛 목록에는 봇이 도는 이 맥이 들어 있어서다.
//! 같은 주소를 매번 묻지 않게 잠깐 기억한다(맞으면 60초, 틀리면 5초).

use std::collections::HashMap;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use engram_core::json::{self, Value};
use engram_core::proc;

const WHOIS_TIMEOUT: Duration = Duration::from_secs(3);
const KEEP_OK: Duration = Duration::from_secs(60);
const KEEP_FAIL: Duration = Duration::from_secs(5);
/// 기억하는 주소 수. 넘으면 비우고 다시 묻는다.
const KEEP_MAX: usize = 256;

/// 사람 기기면 그 이름(MagicDNS), 아니면 까닭 코드.
pub type Answer = Result<String, &'static str>;

pub struct Devices {
    listed: Vec<String>,
    bin: String,
    seen: Mutex<HashMap<String, (Instant, Answer)>>,
}

/// `[A-Za-z0-9.-]{1,253}`.
fn dns_name(s: &str) -> bool {
    (1..=253).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// 한 번 묻는다. 막히는 부름이다.
pub fn whois(listed: &[String], bin: &str, ip: &str) -> Answer {
    if listed.is_empty() {
        return Err("no_devices");
    }
    if bin.contains('\0') || ip.contains('\0') {
        return Err("whois_bad_json");
    }
    let mut cmd = Command::new(bin);
    cmd.args(["whois", "--json", ip]);
    // 앱 안 CLI 는 TERM 이 없으면(launchd) GUI 를 띄우려다 실패한다
    cmd.env("TERM", std::env::var_os("TERM").filter(|t| !t.is_empty()).unwrap_or_else(|| "dumb".into()));
    let r = match proc::run(&mut cmd, WHOIS_TIMEOUT) {
        Ok(r) => r,
        Err(proc::RunError::Timeout) => return Err("whois_timeout"),
        Err(proc::RunError::Os(_)) => return Err("whois_missing"),
    };
    if !r.status.success() {
        return Err("whois_exit");
    }
    let Some(out) = proc::text(&r.stdout) else { return Err("whois_bad_json") };
    let got = json::loads(&out).ok();
    let node = |k: &str| match got.as_ref()? {
        Value::Dict(d) => match d.get("Node")? {
            Value::Dict(n) => match n.get(k)? {
                Value::Str(s) => Some(s.clone()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    let (Some(sid), Some(name)) = (node("StableID"), node("Name")) else { return Err("whois_bad_json") };
    if sid.is_empty() || !dns_name(&name) {
        return Err("whois_bad_json");
    }
    if !listed.contains(&sid) {
        return Err("not_listed");
    }
    Ok(name.trim_end_matches('.').to_owned())
}

impl Devices {
    pub fn new(listed: Vec<String>, bin: String) -> Devices {
        Devices { listed, bin, seen: Mutex::new(HashMap::new()) }
    }

    /// 이 주소의 기기가 사람 기기인가.
    pub async fn human(&self, ip: &str) -> Answer {
        if self.listed.is_empty() {
            return Err("no_devices");
        }
        if let Some((at, a)) = self.seen.lock().ok().and_then(|m| m.get(ip).cloned()) {
            let keep = if a.is_ok() { KEEP_OK } else { KEEP_FAIL };
            if at.elapsed() < keep {
                return a;
            }
        }
        let (listed, bin, addr) = (self.listed.clone(), self.bin.clone(), ip.to_owned());
        let a = tokio::task::spawn_blocking(move || whois(&listed, &bin, &addr)).await.unwrap_or(Err("whois_exit"));
        if let Ok(mut m) = self.seen.lock() {
            if m.len() >= KEEP_MAX {
                m.clear();
            }
            m.insert(ip.to_owned(), (Instant::now(), a.clone()));
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whois_says_why() {
        let list = vec!["nX".to_owned()];
        assert_eq!(whois(&[], "/usr/bin/true", "x"), Err("no_devices"));
        assert_eq!(whois(&list, "/없는/곳", "x"), Err("whois_missing"));
        assert_eq!(whois(&list, "/usr/bin/false", "x"), Err("whois_exit"));
        assert_eq!(whois(&list, "/usr/bin/true", "x"), Err("whois_bad_json"));
        assert_eq!(whois(&list, "a\0b", "x"), Err("whois_bad_json"));
    }
}
