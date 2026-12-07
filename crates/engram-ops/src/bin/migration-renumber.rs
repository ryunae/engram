//! `migration-renumber`. PR 이 더한 마이그레이션 번호가 바탕 브랜치와 겹치면 바탕 끝 다음 번호로 다시 매긴다.
//!
//!   migration-renumber --base <바탕> [--write]
//!
//! 지금 폴더(git 작업 폴더, PR 머리)를 본다. 마이그레이션 폴더(`engram/migrations`, `modules/<이름>/migrations`)마다
//! 바탕에 없고 여기 새로 생긴 `NNN_이름.sql` 을 PR 이 더한 것으로 본다. 그중 하나라도 번호가 바탕의 가장 큰 번호 이하이거나
//! 서로 겹치면, 더한 것 전부를 (옛 번호, 이름) 차례로 바탕 끝 + 1 부터 다시 매긴다. 아니면 아무것도 하지 않는다.
//! 두 PR 이 같은 번호를 따로 잡으면 git 은 충돌을 내지 않고(이름이 다름) `engram-migrate` 가 배포 때 멈춘다. 그 자리를 머지 전에 푼다.
//!
//! `--write` 면 파일 이름을 바꾸고, PR 이 더한 줄(바탕과의 merge-base 대비)에서 번호를 고친다.
//! - 모든 파일: 숫자 세 자리 토큰(앞뒤가 숫자가 아닌 `091`)이 옛 번호면 새 번호로. `091_log_kind.sql`, `(091)`, `091 부터` 가 모두 바뀐다.
//! - `tests/` 아래 파일 중 `migrate_upto` 나 `version(` 가 든 줄: 숫자 토큰(자리 수 무관)이 옛 번호면 새 번호, 옛 번호 - 1 이면 새 번호 - 1 로.
//!   「그 앞까지만 올린 DB」(`migrate_upto(&db, Some(90))`, `version(&db) <= 90`)를 따라 옮긴다.
//!
//! PR 이 원래 있던 줄과 다른 파일은 건드리지 않는다. 고친 것은 줄마다 출력한다. 번호를 고친 뒤의 맞고 틀림은 전체 검사(engram-check)가 본다.
//! 종료 코드: 0 할 일 없음 또는 고침(--write), 1 고칠 것이 있음(--write 없이), 2 사용 오류.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, ExitCode};

use engram_ops::{err, out};

const USAGE: &str = "usage: migration-renumber --base REV [--write]";

/// `^(\d{3})_([a-z0-9_]+)\.sql$` 의 번호. `engram-migrate` 의 파일 이름 규칙과 같다.
fn number(name: &str) -> Option<u32> {
    let stem = name.strip_suffix(".sql")?;
    let (digits, rest) = (stem.get(..3)?, stem.get(3..)?);
    let rest = rest.strip_prefix('_')?;
    (digits.bytes().all(|b| b.is_ascii_digit())
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
    .then(|| digits.parse().ok())
    .flatten()
}

fn git(args: &[&str]) -> Result<String, String> {
    let o = Command::new("git").args(["-c", "core.quotepath=false"]).args(args).output().map_err(|e| format!("git: {e}"))?;
    if !o.status.success() {
        return Err(format!("git {} 실패: {}", args.join(" "), String::from_utf8_lossy(&o.stderr).trim()));
    }
    String::from_utf8(o.stdout).map_err(|_| format!("git {}: UTF-8 아님", args.join(" ")))
}

/// 마이그레이션 폴더 하나 안의 `(파일 이름)` 들. `rev` 의 나무에서 읽는다.
fn names_in(rev: &str, dir: &str) -> Result<Vec<String>, String> {
    let raw = git(&["ls-tree", "--name-only", rev, &format!("{dir}/")])?;
    Ok(raw.lines().filter_map(|p| p.rsplit('/').next()).filter(|n| number(n).is_some()).map(str::to_owned).collect())
}

/// HEAD 에 있는 마이그레이션 폴더들.
fn migration_dirs() -> Result<Vec<String>, String> {
    let raw = git(&["ls-tree", "-r", "--name-only", "HEAD"])?;
    let dirs: BTreeSet<String> = raw
        .lines()
        .filter_map(|p| p.rsplit_once('/'))
        .filter(|(dir, name)| {
            number(name).is_some()
                && (*dir == "engram/migrations"
                    || dir.strip_prefix("modules/").and_then(|r| r.strip_suffix("/migrations")).is_some_and(|m| !m.contains('/')))
        })
        .map(|(dir, _)| dir.to_owned())
        .collect();
    Ok(dirs.into_iter().collect())
}

/// 폴더 하나의 다시 매김. `(옛 이름, 새 이름, 옛 번호, 새 번호)`. 고칠 것이 없으면 빈 목록이다.
fn plan_dir(base: &str, dir: &str) -> Result<Vec<(String, String, u32, u32)>, String> {
    let before: BTreeSet<String> = names_in(base, dir)?.into_iter().collect();
    let mut added: Vec<(u32, String)> =
        names_in("HEAD", dir)?.into_iter().filter(|n| !before.contains(n)).filter_map(|n| number(&n).map(|v| (v, n))).collect();
    if added.is_empty() {
        return Ok(Vec::new());
    }
    added.sort();
    let top = before.iter().filter_map(|n| number(n)).max().unwrap_or(0);
    let twins = added.windows(2).any(|w| w[0].0 == w[1].0);
    if !twins && added.iter().all(|(v, _)| *v > top) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for (i, (old, name)) in added.into_iter().enumerate() {
        let new = top + 1 + i as u32;
        if new > 999 {
            return Err(format!("{dir}: 새 번호가 999 를 넘는다"));
        }
        if new != old {
            out.push((name.clone(), format!("{new:03}{}", &name[3..]), old, new));
        }
    }
    Ok(out)
}

/// 줄 안의 숫자 덩이(앞뒤가 ASCII 숫자가 아닌 것)를 `f` 로 바꾼다. `f` 가 `None` 이면 그대로 둔다.
fn map_digit_runs(line: &str, f: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(line.len());
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let start = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            let run = &line[start..i];
            out.push_str(&f(run).unwrap_or_else(|| run.to_owned()));
        } else {
            let ch = line[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8().max(1);
        }
    }
    out
}

/// 더한 줄 하나를 고친다. `map` 은 옛 번호 → 새 번호다.
fn rewrite_line(path: &str, line: &str, map: &BTreeMap<u32, u32>) -> String {
    let padded = map_digit_runs(line, |run| {
        (run.len() == 3).then(|| run.parse::<u32>().ok()).flatten().and_then(|v| map.get(&v)).map(|n| format!("{n:03}"))
    });
    let test_line =
        (path.starts_with("tests/") || path.contains("/tests/")) && (line.contains("migrate_upto") || line.contains("version("));
    if !test_line {
        return padded;
    }
    // 앞까지만 올린 번호(옛 번호 - 1)도 따라 옮긴다. 원래 줄에서 찾아야 위에서 바꾼 것을 또 바꾸지 않는다
    let prev: BTreeMap<u32, u32> = map.iter().filter(|(o, _)| **o > 0).map(|(o, n)| (o - 1, n - 1)).collect();
    map_digit_runs(line, |run| {
        let v: u32 = run.parse().ok()?;
        let n = map.get(&v).or_else(|| prev.get(&v).filter(|_| !map.contains_key(&v)))?;
        Some(if run.len() == 3 && run.starts_with('0') { format!("{n:03}") } else { n.to_string() })
    })
}

/// `git diff -U0` 에서 `[(경로, [HEAD 쪽 줄 번호])]`.
fn added_line_numbers(patch: &str) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    let (mut n, mut header) = (0usize, false);
    for line in patch.split('\n') {
        if line.starts_with("diff --git ") {
            header = true;
        } else if header && let Some(p) = line.strip_prefix("+++ ") {
            if p != "/dev/null" {
                out.push((p.trim_matches('"').chars().skip(2).collect(), Vec::new()));
            }
        } else if let Some(rest) = line.strip_prefix("@@ ") {
            header = false;
            n = rest.split(' ').nth(1).and_then(|s| s.trim_start_matches('+').split(',').next()).and_then(|s| s.parse().ok()).unwrap_or(0);
        } else if !header && line.starts_with('+') {
            if let Some((_, v)) = out.last_mut() {
                v.push(n);
            }
            n += 1;
        }
    }
    out
}

fn run(base: &str, write: bool) -> Result<bool, String> {
    let top = git(&["rev-parse", "--show-toplevel"])?;
    std::env::set_current_dir(Path::new(top.trim())).map_err(|e| e.to_string())?;
    git(&["rev-parse", "--verify", "-q", &format!("{base}^{{commit}}")])?;
    let mut renames = Vec::new();
    let mut map: BTreeMap<String, BTreeMap<u32, u32>> = BTreeMap::new();
    for dir in migration_dirs()? {
        for (old, new, o, n) in plan_dir(base, &dir)? {
            out(&format!("{dir}/{old} -> {dir}/{new}"));
            map.entry(dir.clone()).or_default().insert(o, n);
            renames.push((format!("{dir}/{old}"), format!("{dir}/{new}")));
        }
    }
    if renames.is_empty() {
        return Ok(false);
    }
    if !write {
        return Ok(true);
    }
    // 번호는 폴더마다 따로다. 줄은 코어 폴더(engram/migrations)의 번호로 고치고, 모듈 폴더 안의 파일은 그 모듈 번호로 고친다
    let core = map.get("engram/migrations").cloned().unwrap_or_default();
    let mb = git(&["merge-base", base, "HEAD"])?;
    let patch = git(&["diff", "-U0", "--no-color", "--no-ext-diff", "--no-renames", mb.trim(), "HEAD"])?;
    for (path, lines) in added_line_numbers(&patch) {
        let m = map
            .iter()
            .find(|(d, _)| d.as_str() != "engram/migrations" && path.starts_with(&format!("{}/", d.trim_end_matches("/migrations"))))
            .map_or(&core, |x| x.1);
        if m.is_empty() || lines.is_empty() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue }; // 바이너리·지운 파일은 건너뛴다
        let mut changed = 0;
        let mut body: Vec<String> = text.split('\n').map(str::to_owned).collect();
        for n in lines {
            let Some(l) = body.get_mut(n.wrapping_sub(1)) else { continue };
            let (core_line, cr) = match l.strip_suffix('\r') {
                Some(s) => (s.to_owned(), "\r"),
                None => (l.clone(), ""),
            };
            let fixed = rewrite_line(&path, &core_line, m);
            if fixed != core_line {
                out(&format!("  {path}:{n}"));
                *l = fixed + cr;
                changed += 1;
            }
        }
        if changed > 0 {
            std::fs::write(&path, body.join("\n")).map_err(|e| format!("{path}: {e}"))?;
        }
    }
    for (old, new) in &renames {
        std::fs::rename(old, new).map_err(|e| format!("{old} -> {new}: {e}"))?;
    }
    Ok(true)
}

fn main() -> ExitCode {
    let args = engram_ops::args();
    let (mut base, mut write) = (None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                out(USAGE);
                return ExitCode::SUCCESS;
            }
            "--write" => write = true,
            "--base" => base = it.next().cloned(),
            s if s.starts_with("--base=") => base = Some(s["--base=".len()..].to_owned()),
            _ => {
                err(&format!("{USAGE}\nmigration-renumber: 모르는 인자: {a}"));
                return ExitCode::from(2);
            }
        }
    }
    let Some(base) = base.filter(|b| !b.is_empty()) else {
        err(&format!("{USAGE}\nmigration-renumber: --base 가 필요하다"));
        return ExitCode::from(2);
    };
    match run(&base, write) {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) if write => ExitCode::SUCCESS,
        Ok(true) => ExitCode::from(1),
        Err(e) => {
            err(&format!("migration-renumber: {e}"));
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_lines() {
        assert_eq!(number("091_log_kind.sql"), Some(91));
        assert_eq!(number("91_x.sql"), None);
        assert_eq!(number("091_X.sql"), None);
        let m: BTreeMap<u32, u32> = [(91, 92)].into();
        assert_eq!(
            rewrite_line("DESIGN.md", "종류를 나눴다(091). 0910 과 1091 은 둔다, 090 도", &m),
            "종류를 나눴다(092). 0910 과 1091 은 둔다, 090 도"
        );
        assert_eq!(rewrite_line("engram/migrations/091_log_kind.sql", "-- 091: 작업일지", &m), "-- 092: 작업일지");
        assert_eq!(
            rewrite_line("crates/x/tests/a.rs", r#"ck.check_d("M0 090 까지만", ok && version(&db) <= 90, x);"#, &m),
            r#"ck.check_d("M0 091 까지만", ok && version(&db) <= 91, x);"#
        );
        assert_eq!(
            rewrite_line("crates/x/tests/a.rs", "let up = migrate_upto(&db, Some(90));", &m),
            "let up = migrate_upto(&db, Some(91));"
        );
        assert_eq!(rewrite_line("crates/x/tests/a.rs", "assert!(version(&db) >= 91);", &m), "assert!(version(&db) >= 92);");
        assert_eq!(rewrite_line("crates/x/tests/a.rs", "let n = 90; // 091", &m), "let n = 90; // 092");
        // 이어진 두 번호: 91→92, 92→93. 92 는 옛 번호로만 읽는다(앞 번호 규칙과 겹치지 않음)
        let m2: BTreeMap<u32, u32> = [(91, 92), (92, 93)].into();
        assert_eq!(
            rewrite_line("crates/x/tests/a.rs", "migrate_upto(&db, Some(91)); version(&db) >= 92", &m2),
            "migrate_upto(&db, Some(92)); version(&db) >= 93"
        );
        assert_eq!(rewrite_line("a.rs", "가 091 나 092 다 093", &m2), "가 092 나 093 다 093");
    }

    #[test]
    fn diff_numbers() {
        let p = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,0 +2,2 @@\n+a\n+b\n@@ -5 +7 @@\n-c\n+d\ndiff --git a/y b/y\nnew file mode 100644\n--- /dev/null\n+++ b/y\n@@ -0,0 +1 @@\n+z\n";
        assert_eq!(added_line_numbers(p), vec![("x".to_owned(), vec![2, 3, 7]), ("y".to_owned(), vec![1])]);
    }
}
