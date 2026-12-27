//! launchd 에서 꺼 둔 작업. 꺼 둔 배치는 「N일 넘게 안 돎」을 띄우지 않는다.
//! 이름표는 `com.<맥 사용자>.<이름>` 이고(`bin/engram-deploy` 의 `LABEL`), plist 는 `~/Library/LaunchAgents/<이름표>.plist` 다.
//! 옛 화면의 예약 작업 화면(`/schedule`)도 같은 규칙으로 읽는다.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const RUN_TIMEOUT: Duration = Duration::from_secs(5);

/// 명령 하나. (성공했는지, stdout + stderr). 못 띄우거나 시간이 넘으면 None.
pub fn run(prog: &str, args: &[&str]) -> Option<(bool, String)> {
    let out = engram_core::proc::run(Command::new(prog).args(args), RUN_TIMEOUT).ok()?;
    Some((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)))
}

/// 이 맥의 사용자 이름. 이름표에 넣을 수 있는 글자만이면 그 이름.
pub fn user_name() -> Option<String> {
    let name = std::env::var("USER").ok().filter(|u| !u.is_empty()).or_else(|| {
        let (ok, out) = run("id", &["-un"])?;
        ok.then(|| out.trim().to_owned())
    })?;
    name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)).then_some(name).filter(|n| !n.is_empty())
}

/// `launchctl print-disabled` 에서 이 이름표가 꺼졌는지. 새 맥은 `=> disabled`, 옛 맥은 `=> true` 다.
pub fn disabled_in(text: &str, label: &str) -> bool {
    let key = format!("\"{label}\" =>");
    text.lines().filter_map(|l| l.trim().strip_prefix(&key)).any(|v| matches!(v.trim(), "disabled" | "true"))
}

/// 사용자 영역(`gui/<uid>`)의 launchd 작업들.
pub struct Agents {
    pub domain: String,
    pub prefix: String,
    pub dir: PathBuf,
}

impl Agents {
    /// 이 맥의 사용자 영역. 사용자 이름이나 HOME 을 모르면 None.
    pub fn system() -> Option<Agents> {
        let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
        // SAFETY: getuid 는 늘 성공하고 아무것도 바꾸지 않는다
        let uid = unsafe { libc::getuid() };
        Some(Agents {
            domain: format!("gui/{uid}"),
            prefix: format!("com.{}", user_name()?),
            dir: PathBuf::from(home).join("Library/LaunchAgents"),
        })
    }

    pub fn label(&self, name: &str) -> String {
        format!("{}.{name}", self.prefix)
    }

    pub fn plist(&self, label: &str) -> PathBuf {
        self.dir.join(format!("{label}.plist"))
    }

    /// `names` 가운데 꺼 둔 것: plist 가 안 깔렸거나 `launchctl` 에 꺼짐. `launchctl` 을 못 부르면 깔린 것은 켜진 것으로 본다.
    pub fn off(&self, names: &[&'static str]) -> Vec<&'static str> {
        let disabled = run("launchctl", &["print-disabled", &self.domain]).map(|r| r.1).unwrap_or_default();
        names.iter().copied().filter(|n| is_off(&self.plist(&self.label(n)), &disabled, &self.label(n))).collect()
    }
}

fn is_off(plist: &Path, disabled: &str, label: &str) -> bool {
    !plist.is_file() || disabled_in(disabled, label)
}

/// 띠가 보는 배치([`crate::WATCHED`]) 가운데 꺼 둔 것. 이 맥 사용자를 모르면 빈 목록(모두 켜진 것으로 본다).
pub fn watched_off() -> Vec<&'static str> {
    let names: Vec<&'static str> = crate::WATCHED.iter().map(|w| w.0).collect();
    Agents::system().map(|a| a.off(&names)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_means_not_installed_or_disabled() {
        let tmp = engram_testkit::Tmp::new("band-agents");
        let a = Agents { domain: "gui/0".into(), prefix: "com.example".into(), dir: tmp.path().to_path_buf() };
        std::fs::write(a.plist(&a.label("on")), "").unwrap();
        std::fs::write(a.plist(&a.label("off")), "").unwrap();
        let text =
            "disabled services = {\n\t\"com.example.off\" => disabled\n\t\"com.example.on\" => enabled\n\t\"com.example.old\" => true\n}";
        assert!(!is_off(&a.plist(&a.label("on")), text, &a.label("on")));
        assert!(is_off(&a.plist(&a.label("off")), text, &a.label("off")));
        assert!(is_off(&a.plist(&a.label("gone")), text, &a.label("gone")), "안 깔린 것");
        assert!(disabled_in(text, "com.example.old"), "옛 맥의 => true");
    }
}
