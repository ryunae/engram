//! `check-audit`. `cargo audit --json` 결과를 표준 입력으로 받아, 어떤 권고로 검사를 멈출지 가른다.
//!
//!   cargo audit -q --json | check-audit [--base REV] [--all] [--crates]
//!
//! 머지 검사(기본): 권고가 붙은 크레이트 중 다음만 멈춘다(종료 1). 나머지는 경고만 찍고 통과한다(12/7).
//! - 이 PR 이 새로 들이거나 판을 바꾼 크레이트: 지금 폴더의 `Cargo.lock` 에 있고 바탕(`REV:Cargo.lock`)에는 없는 (이름, 판).
//! - 공유 서버(`engram-share`, 밖으로 열린 서버)가 쓰는 크레이트: `cargo tree -p engram-statuspage -e normal` 에 있는 (이름, 판).
//!   `engram-share` 는 `engram-statuspage` 패키지의 실행 파일이라 cargo tree 로는 실행 파일만 따로 못 본다. 패키지 전체를 본다(더 넓게 막는 쪽).
//!
//! main 에 이미 있던 크레이트의 새 권고로 관계없는 PR 이 모두 멈추던 것(PR 19, serde_json)을 푼다. 그 권고는 매일 아침
//! `bin/engram-audit-daily` 가 main 전체를 보고 `cargo update` 고침 PR 을 만든다.
//!
//! 바탕: `--base`, 없으면 환경변수 `ENGRAM_CHECK_AUDIT_BASE`(bin/engram-merge 가 머지 바탕 커밋을 넣는다), 없으면 `git merge-base HEAD origin/main`.
//! 바탕 `Cargo.lock` 이나 공유 서버 의존성을 못 읽으면 모든 권고로 멈춘다(예전 동작). 모르면 막는 쪽이다.
//!
//! `--all`: 모든 권고로 멈춘다(매일 아침 점검). `--crates`: 권고가 붙은 크레이트를 `이름@판` 으로 한 줄씩 표준 출력에 찍는다
//! (`cargo update -p` 에 그대로 넘긴다). 사람이 읽을 보고는 늘 표준 오류로 간다.
//! 권고 무시는 cargo audit 이 `.cargo/audit.toml` 로 이미 처리한 뒤라 여기서 다시 보지 않는다.
//!
//! 종료 코드: 0 멈출 권고 없음, 1 멈출 권고 있음, 2 사용 오류, 3 입력이 cargo audit 보고서가 아님(권고 DB 받기 실패 등).

use std::collections::BTreeSet;
use std::io::Read;
use std::process::{Command, ExitCode};

use engram_ops::{err, out};
use serde_json::Value;

const USAGE: &str = "usage: cargo audit -q --json | check-audit [--base REV] [--all] [--crates]";
/// 공유 서버 실행 파일(`engram-share`)이 든 패키지.
const SHARE_PACKAGE: &str = "engram-statuspage";

type Pkg = (String, String);

#[derive(Debug, PartialEq)]
struct Vuln {
    id: String,
    name: String,
    version: String,
    title: String,
    patched: Vec<String>,
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Verdict {
    /// --all
    All,
    /// 바탕이나 공유 서버 의존성을 못 읽어 예전처럼 막는다
    Unknown,
    Changed,
    Share,
    Existing,
}

impl Verdict {
    fn blocks(self) -> bool {
        self != Verdict::Existing
    }
    fn label(self) -> &'static str {
        match self {
            Verdict::All => "멈춤",
            Verdict::Unknown => "멈춤: 바탕이나 공유 서버 의존성을 못 읽어 모든 권고로 멈춘다",
            Verdict::Changed => "멈춤: 이 변경이 새로 들이거나 판을 바꾼 크레이트",
            Verdict::Share => "멈춤: 공유 서버(engram-share)가 쓰는 크레이트",
            Verdict::Existing => "경고만: main 에 이미 있던 크레이트(매일 아침 점검이 고침 PR 을 만든다)",
        }
    }
}

fn s(v: &Value, path: &[&str]) -> String {
    let mut cur = v;
    for k in path {
        cur = &cur[*k];
    }
    cur.as_str().unwrap_or("").to_owned()
}

/// cargo audit --json 보고서의 취약점과 경고 줄. 보고서 모양이 아니면 None.
fn parse_report(text: &str) -> Option<(Vec<Vuln>, Vec<String>)> {
    let v: Value = serde_json::from_str(text.trim()).ok()?;
    let list = v.get("vulnerabilities")?.get("list")?.as_array()?;
    let vulns = list
        .iter()
        .map(|x| Vuln {
            id: s(x, &["advisory", "id"]),
            name: s(x, &["package", "name"]),
            version: s(x, &["package", "version"]),
            title: s(x, &["advisory", "title"]),
            patched: x["versions"]["patched"]
                .as_array()
                .map(|a| a.iter().filter_map(|p| p.as_str().map(str::to_owned)).collect())
                .unwrap_or_default(),
        })
        .collect();
    let mut warns = Vec::new();
    if let Some(m) = v.get("warnings").and_then(Value::as_object) {
        for (kind, arr) in m {
            for w in arr.as_array().into_iter().flatten() {
                let id = s(w, &["advisory", "id"]);
                let id = if id.is_empty() { String::new() } else { format!(" {id}") };
                warns.push(format!("{kind}{id} {} {}", s(w, &["package", "name"]), s(w, &["package", "version"])));
            }
        }
    }
    Some((vulns, warns))
}

/// Cargo.lock 의 (이름, 판) 전부.
fn lock_packages(text: &str) -> Result<BTreeSet<Pkg>, String> {
    let v: toml::Value = toml::from_str(text).map_err(|e| format!("Cargo.lock 을 읽지 못함: {e}"))?;
    let mut set = BTreeSet::new();
    for p in v.get("package").and_then(toml::Value::as_array).into_iter().flatten() {
        if let (Some(n), Some(ver)) = (p.get("name").and_then(toml::Value::as_str), p.get("version").and_then(toml::Value::as_str)) {
            set.insert((n.to_owned(), ver.to_owned()));
        }
    }
    Ok(set)
}

/// `cargo tree --prefix none -f "{p}"` 의 줄(`이름 v판 (경로)`, 중복은 끝에 `(*)`)에서 (이름, 판).
fn tree_packages(text: &str) -> BTreeSet<Pkg> {
    text.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let name = w.next()?;
            let ver = w.next()?.strip_prefix('v')?;
            Some((name.to_owned(), ver.to_owned()))
        })
        .collect()
}

fn classify(v: &Vuln, all: bool, ctx: Option<(&BTreeSet<Pkg>, &BTreeSet<Pkg>)>) -> Verdict {
    if all {
        return Verdict::All;
    }
    let Some((changed, share)) = ctx else { return Verdict::Unknown };
    let key = (v.name.clone(), v.version.clone());
    if changed.contains(&key) {
        Verdict::Changed
    } else if share.contains(&key) {
        Verdict::Share
    } else {
        Verdict::Existing
    }
}

fn git(args: &[&str]) -> Result<String, String> {
    let o = Command::new("git").args(args).output().map_err(|e| format!("git 을 못 돌림: {e}"))?;
    if !o.status.success() {
        return Err(format!("git {} 실패: {}", args.join(" "), String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// (바뀐 크레이트, 공유 서버 의존성).
fn context(base: Option<String>) -> Result<(String, BTreeSet<Pkg>, BTreeSet<Pkg>), String> {
    let base = match base.filter(|b| !b.is_empty()) {
        Some(b) => b,
        None => git(&["merge-base", "HEAD", "origin/main"])?.trim().to_owned(),
    };
    let before = lock_packages(&git(&["show", &format!("{base}:Cargo.lock")])?)?;
    let now = lock_packages(&std::fs::read_to_string("Cargo.lock").map_err(|e| format!("Cargo.lock: {e}"))?)?;
    let changed = now.difference(&before).cloned().collect();
    let o = Command::new("cargo")
        .args(["tree", "--locked", "-q", "-p", SHARE_PACKAGE, "-e", "normal", "--prefix", "none", "-f", "{p}"])
        .output()
        .map_err(|e| format!("cargo tree 를 못 돌림: {e}"))?;
    if !o.status.success() {
        return Err(format!("cargo tree -p {SHARE_PACKAGE} 실패: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    let share = tree_packages(&String::from_utf8_lossy(&o.stdout));
    if share.is_empty() {
        return Err(format!("cargo tree -p {SHARE_PACKAGE} 가 비었다"));
    }
    Ok((base, changed, share))
}

fn main() -> ExitCode {
    let args = engram_ops::args();
    let (mut base, mut all, mut crates) = (std::env::var("ENGRAM_CHECK_AUDIT_BASE").ok(), false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                out(USAGE);
                return ExitCode::SUCCESS;
            }
            "--all" => all = true,
            "--crates" => crates = true,
            "--base" => base = it.next().cloned(),
            s if s.starts_with("--base=") => base = Some(s["--base=".len()..].to_owned()),
            _ => {
                err(&format!("{USAGE}\ncheck-audit: 모르는 인자: {a}"));
                return ExitCode::from(2);
            }
        }
    }
    let mut text = String::new();
    if std::io::stdin().read_to_string(&mut text).is_err() {
        err("check-audit: 표준 입력을 읽지 못함");
        return ExitCode::from(3);
    }
    let Some((vulns, warns)) = parse_report(&text) else {
        err("check-audit: 입력이 cargo audit --json 보고서가 아니다");
        return ExitCode::from(3);
    };
    for w in &warns {
        err(&format!("engram-check: 의존성 경고(멈추지 않음): {w}"));
    }
    if vulns.is_empty() {
        return ExitCode::SUCCESS;
    }
    let ctx = if all {
        None
    } else {
        match context(base) {
            Ok((b, changed, share)) => {
                err(&format!(
                    "engram-check: 의존성 권고 {}개. 바탕 {} 대비 새로 들이거나 판을 바꾼 크레이트 {}개, 공유 서버 의존성 {}개로 가른다",
                    vulns.len(),
                    b.chars().take(7).collect::<String>(),
                    changed.len(),
                    share.len()
                ));
                Some((changed, share))
            }
            Err(e) => {
                err(&format!("engram-check: {e}"));
                None
            }
        }
    };
    let mut blocked = 0;
    let mut names = BTreeSet::new();
    for v in &vulns {
        let verdict = classify(v, all, ctx.as_ref().map(|(c, s)| (c, s)));
        if verdict.blocks() {
            blocked += 1;
        }
        let fix = if v.patched.is_empty() { "고친 판 없음".to_owned() } else { format!("고친 판 {}", v.patched.join(", ")) };
        err(&format!("engram-check: {} {} {} ({}) | {} | {}", v.id, v.name, v.version, v.title, fix, verdict.label()));
        names.insert(format!("{}@{}", v.name, v.version));
    }
    if crates {
        for n in &names {
            out(n);
        }
    }
    if blocked > 0 { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = r#"{"database":{},"lockfile":{"dependency-count":3},
      "vulnerabilities":{"found":true,"count":2,"list":[
        {"advisory":{"id":"RUSTSEC-2026-0001","package":"serde_json","title":"t1"},
         "versions":{"patched":[">=1.0.200"],"unaffected":[]},"package":{"name":"serde_json","version":"1.0.100"}},
        {"advisory":{"id":"RUSTSEC-2026-0002","package":"newdep","title":"t2"},
         "versions":{"patched":[],"unaffected":[]},"package":{"name":"newdep","version":"0.2.0"}}]},
      "warnings":{"unmaintained":[{"kind":"unmaintained","advisory":{"id":"RUSTSEC-2025-0009"},"package":{"name":"old","version":"0.1.0"}}],
                  "yanked":[{"kind":"yanked","advisory":null,"package":{"name":"y","version":"1.0.0"}}]}}"#;

    fn set(items: &[(&str, &str)]) -> BTreeSet<Pkg> {
        items.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect()
    }

    #[test]
    fn reads_report() {
        let (v, w) = parse_report(REPORT).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].id, "RUSTSEC-2026-0001");
        assert_eq!(v[0].patched, vec![">=1.0.200"]);
        assert_eq!(w, vec!["unmaintained RUSTSEC-2025-0009 old 0.1.0", "yanked y 1.0.0"]);
        // 권고 DB 받기 실패 같은 글은 보고서가 아니다
        assert!(parse_report("").is_none());
        assert!(parse_report("error: couldn't fetch advisory database").is_none());
        assert!(parse_report(r#"{"vulnerabilities":{"found":false,"count":0,"list":[]},"warnings":{}}"#).unwrap().0.is_empty());
    }

    #[test]
    fn lock_and_tree() {
        let lock = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"a\"\nversion = \"2.0.0\"\nsource = \"x\"\n";
        assert_eq!(lock_packages(lock).unwrap(), set(&[("a", "1.0.0"), ("a", "2.0.0")]));
        let tree = "engram-statuspage v0.1.0 (/x/crates/engram-statuspage)\nserde_json v1.0.100\nitoa v1.0.1 (*)\n\n";
        assert_eq!(tree_packages(tree), set(&[("engram-statuspage", "0.1.0"), ("itoa", "1.0.1"), ("serde_json", "1.0.100")]));
    }

    #[test]
    fn splits_new_share_and_existing() {
        let (v, _) = parse_report(REPORT).unwrap();
        let changed = set(&[("newdep", "0.2.0")]);
        let share = set(&[("itoa", "1.0.1")]);
        // main 에 있던 serde_json 은 공유 서버가 안 쓰면 경고만, PR 이 들인 newdep 는 멈춤
        assert_eq!(classify(&v[0], false, Some((&changed, &share))), Verdict::Existing);
        assert_eq!(classify(&v[1], false, Some((&changed, &share))), Verdict::Changed);
        // 공유 서버가 쓰면 main 에 있던 것도 멈춤
        let share = set(&[("serde_json", "1.0.100")]);
        assert_eq!(classify(&v[0], false, Some((&changed, &share))), Verdict::Share);
        // 판만 바꿔도 새로 들인 것이다(바탕에 없는 (이름, 판))
        let changed = set(&[("serde_json", "1.0.100")]);
        assert_eq!(classify(&v[0], false, Some((&changed, &BTreeSet::new()))), Verdict::Changed);
        // 바탕을 못 읽으면 예전처럼 다 멈춤, --all 도 다 멈춤
        assert!(classify(&v[0], false, None).blocks());
        assert!(classify(&v[0], true, Some((&BTreeSet::new(), &BTreeSet::new()))).blocks());
        assert!(!Verdict::Existing.blocks());
    }
}
