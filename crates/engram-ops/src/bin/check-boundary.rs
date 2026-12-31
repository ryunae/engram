//! `bin/check-boundary`. 공개 저장소에 개인·업무 고유 내용이 들어가지 않게 막는 경계 검사.
//!
//!   check-boundary --tracked          git ls-files 의 모든 파일(인덱스 내용)
//!   check-boundary --staged           커밋하려고 올린 파일(pre-commit)
//!   check-boundary --push <범위>      밀어 올릴 커밋의 더한 줄, 커밋 메시지, 작성자 이메일(pre-push)
//!   check-boundary --commits <범위>   범위의 커밋 전부. 원격에 있어도 본다(bin/engram-merge 가 PR 커밋을 본다)
//!   check-boundary --stdin            표준 입력의 글
//!   check-boundary --pr-text          표준 입력의 PR 제목(1줄)과 본문(2줄부터). bin/engram-merge 가 쓴다.
//!                                     본문 첫 줄이 Claude 세션이 붙이는 출처 주석과 꼭 같은 모양이면 그 안의 GitHub 로그인만 빼고 본다
//!
//! 출력은 '경로:줄: 규칙' 뿐이고 찾은 글자는 내지 않는다. 종료 코드: 0 깨끗함, 1 위반, 2 사용 오류.
//! 정규식의 앞뒤를 보는 조건과 `\w`, `\d`, `\b` 는 유니코드 뜻으로 손으로 적는다.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use engram_core::py;
use engram_ops::{err, out};
use regex::Regex;

const NOREPLY_AUTHOR: &str = "@users.noreply.github.com";
/// 클라우드 Claude 세션이 만드는 커밋의 작성자. 개인 값이 없는 고정 주소라 이 하나만 통째로 받는다(도메인은 안 받음).
const AGENT_AUTHOR: &str = "noreply@anthropic.com";
const LABEL_PLACEHOLDER: &str = "example";
const GENERIC: [&str; 9] =
    ["home-path", "launchd-label", "tailnet-host", "cgnat-ip", "email", "age-key", "age-secret", "bot-token", "password"];
/// 비밀번호 자리에 둘 수 있는 값의 첫 글자. 환경 변수(`$`), 자리 표시(`<`, `{`), psql 변수(`:`)다.
const PASSWORD_PLACEHOLDER: [char; 4] = ['$', '<', '{', ':'];
const USAGE: &str = "usage: check-boundary [-h] (--tracked | --staged | --push RANGE | --commits RANGE | --stdin | --pr-text)";
/// PR 본문 첫 줄의 출처 주석. `<!-- claude-projects-attribution: {"github_login":"<로그인>"} -->` 한 줄이다.
const ATTRIBUTION_HEAD: &str = "<!-- claude-projects-attribution: {\"github_login\":\"";
const ATTRIBUTION_TAIL: &str = "\"} -->";

/// `Usage` 는 종료 2, `Crash` 는 종료 1 이다.
enum Halt {
    Usage(String),
    Crash(String),
}

fn crash(s: impl std::fmt::Display) -> Halt {
    Halt::Crash(s.to_string())
}

/// 정규식 `\w`. 유니코드 영숫자와 `_` 다.
fn word(c: char) -> bool {
    py::is_alnum(c) || c == '_'
}

/// 정규식 `\d`. 유니코드 십진 숫자다.
fn digit(c: char) -> bool {
    engram_core::decimal(c).is_some()
}

/// `\w` 가 아닌 글자 하나 또는 끝. `\b` 를 뒤에 둔 자리다.
fn not_word_class() -> String {
    let mut class = String::from("(?:[^_");
    for &(a, b) in py::alnum_ranges() {
        class += &format!("\\x{{{a:X}}}-\\x{{{b:X}}}");
    }
    class + "]|$)"
}

struct Rules {
    home: Regex,
    linux_home: Regex,
    label: Regex,
    tailnet: Regex,
    email: Regex,
    password_line: Regex,
    password_url: Regex,
}

impl Rules {
    fn new() -> Result<Rules, regex::Error> {
        // re.I 의 [A-Za-z] 는 İ ı ſ K(켈빈) 도 받는다. 's' 는 ſ 도 받는다
        let l = "[A-Za-z0-9\\-\\x{130}\\x{131}\\x{17F}\\x{212A}]";
        Ok(Rules {
            home: Regex::new(r"/Users/([A-Za-z0-9._-]+)")?,
            linux_home: Regex::new(r"/home/([A-Za-z0-9._-]+)")?,
            label: Regex::new(r"com\.([A-Za-z0-9-]+)\.")?,
            tailnet: Regex::new(&format!("({l}+(?:\\.{l}+)*\\.[tT][sS\\x{{17F}}]\\.[nN][eE][tT]){}", not_word_class()))?,
            email: Regex::new(r"[A-Za-z0-9._%+-]+@([A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,})")?,
            // 설정 파일 모양의 한 줄만 본다. 열쇠 이름이 password·passwd 로 끝나야 한다(`password_file` 은 아니다)
            password_line: Regex::new(r#"(?i)^\s*(?:export\s+)?[A-Za-z0-9_.-]*pass(?:word|wd)\s*[:=]\s*["']?([^"'\s#,;]+)"#)?,
            password_url: Regex::new(r"(?i)\bpostgres(?:ql)?://[^:/@\s]+:([^@/\s]+)@")?,
        })
    }

    /// 규칙 이름마다 `any(bad(m) for m in rx.finditer(s))`.
    fn hit(&self, name: &str, s: &str) -> bool {
        match name {
            "home-path" => self.home.captures_iter(s).any(|m| &m[1] != "YOURNAME") || self.linux_home(s),
            "launchd-label" => {
                let mut pos = 0;
                while let Some(m) = self.label.captures_at(s, pos) {
                    let all = m.get(0).map_or(0..0, |x| x.range());
                    let before = s[..all.start].chars().next_back();
                    if before.is_some_and(|c| word(c) || c == '.') {
                        pos = all.start + 1;
                        continue;
                    }
                    if &m[1] != LABEL_PLACEHOLDER {
                        return true;
                    }
                    pos = all.end;
                }
                false
            }
            "tailnet-host" => self.tailnet.captures_iter(s).any(|m| !format!(".{}", m[1].to_lowercase()).ends_with(".example.ts.net")),
            "cgnat-ip" => cgnat(s),
            "email" => {
                let mut pos = 0;
                while let Some(m) = self.email.captures_at(s, pos) {
                    let (all, dom) = (m.get(0).map_or(0..0, |x| x.range()), m.get(1).map_or(0..0, |x| x.range()));
                    // (?=[0-9-]*[A-Za-z])
                    if !s[dom.start..]
                        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '-')
                        .starts_with(|c: char| c.is_ascii_alphabetic())
                    {
                        pos = dom.start;
                        continue;
                    }
                    let e = s[all.clone()].to_lowercase();
                    let domain = e.split_once('@').map_or("", |x| x.1);
                    if !(e.ends_with(NOREPLY_AUTHOR) || e == "noreply@anthropic.com" || domain.starts_with("example.")) {
                        return true;
                    }
                    pos = all.end;
                }
                false
            }
            "age-key" => age_key(s),
            "age-secret" => age_secret(s),
            "bot-token" => bot_token(s),
            _ => [&self.password_line, &self.password_url]
                .iter()
                .any(|rx| rx.captures_iter(s).any(|m| !m[1].starts_with(PASSWORD_PLACEHOLDER))),
        }
    }

    /// `/home/<이름>`. 주소의 경로(`https://a.example/home/x`, `{site}/home/x`)는 앞 글자로 거른다.
    fn linux_home(&self, s: &str) -> bool {
        self.linux_home.captures_iter(s).any(|m| {
            let at = m.get(0).map_or(0, |x| x.start());
            let before = s[..at].chars().next_back();
            &m[1] != "YOURNAME" && before.is_none_or(|c| !(word(c) || matches!(c, '.' | '/' | '-' | '}' | '~')))
        })
    }
}

/// `(?<![\d.])100\.\d{1,3}\.\d{1,3}\.\d{1,3}(?!\.?\d)` 이고 100.64.0.0/10 안의 기기 주소.
fn cgnat(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    let run = |at: usize| c[at.min(c.len())..].iter().take_while(|x| digit(**x)).count();
    for p in 0..c.len() {
        if !(c[p..].starts_with(&['1', '0', '0', '.']) && (p == 0 || !(digit(c[p - 1]) || c[p - 1] == '.'))) {
            continue;
        }
        let mut at = p + 4;
        let mut octets = vec![c[p..p + 3].iter().collect::<String>()];
        let mut ok = true;
        for i in 0..3 {
            let n = run(at);
            if !(1..=3).contains(&n) {
                ok = false;
                break;
            }
            octets.push(c[at..at + n].iter().collect());
            at += n;
            if i < 2 {
                if c.get(at) != Some(&'.') {
                    ok = false;
                    break;
                }
                at += 1;
            }
        }
        if !ok || (c.get(at) == Some(&'.') && c.get(at + 1).is_some_and(|x| digit(*x))) {
            continue;
        }
        // ipaddress.ip_address: ASCII 숫자, 앞 0 없음, 255 이하
        let nums: Option<Vec<u32>> = octets
            .iter()
            .map(|o| {
                (o.bytes().all(|b| b.is_ascii_digit()) && !(o.len() > 1 && o.starts_with('0')))
                    .then(|| o.parse().ok())
                    .flatten()
                    .filter(|n| *n <= 255)
            })
            .collect();
        if let Some(n) = nums
            && (64..=127).contains(&n[1])
            && !(n[1] == 64 && n[2] == 0 && n[3] == 0)
        {
            return true;
        }
    }
    false
}

/// `\bage1[02-9ac-hj-np-z]{58}\b`.
fn age_key(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    let key = |x: char| matches!(x, '0' | '2'..='9' | 'a' | 'c'..='h' | 'j'..='n' | 'p'..='z');
    (0..c.len()).any(|p| {
        c[p..].starts_with(&['a', 'g', 'e', '1'])
            && (p == 0 || !word(c[p - 1]))
            && c.get(p + 4..p + 62).is_some_and(|k| k.iter().all(|x| key(*x)))
            && c.get(p + 62).is_none_or(|x| !word(*x))
    })
}

/// `p` 자리에서 `head` 다음에 `n` 글자가 모두 `ok` 이고 앞뒤가 `\w` 가 아닌가.
fn token_at(c: &[char], p: usize, head: &str, n: usize, ok: impl Fn(char) -> bool) -> bool {
    let h: Vec<char> = head.chars().collect();
    let end = p + h.len() + n;
    c[p..].starts_with(&h)
        && (p == 0 || !word(c[p - 1]))
        && c.get(p + h.len()..end).is_some_and(|k| k.iter().all(|x| ok(*x)))
        && c.get(end).is_none_or(|x| !word(*x))
}

/// `\bAGE-SECRET-KEY-1[0-9AC-HJ-NP-Z]{58}\b`. age 개인키다(bech32 대문자).
fn age_secret(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    let key = |x: char| matches!(x, '0' | '2'..='9' | 'A' | 'C'..='H' | 'J'..='N' | 'P'..='Z');
    (0..c.len()).any(|p| token_at(&c, p, "AGE-SECRET-KEY-1", 58, key))
}

/// `\begt_[0-9a-f]{64}\b`. API 봇 토큰이다(`engram-api` 의 `token::PREFIX`).
fn bot_token(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    (0..c.len()).any(|p| token_at(&c, p, "egt_", 64, |x| matches!(x, '0'..='9' | 'a'..='f')))
}

/// PR 본문 첫 줄이 출처 주석과 꼭 같은 모양이면 로그인 자리를 `x` 로 바꾼 줄. 아니면 `None`.
/// 로그인은 GitHub 규칙(영숫자와 `-`, 1~39자, `-` 로 시작·끝나지 않고 `--` 없음)만 받는다. 앞뒤 공백, 다른 키, 둘째 줄 이후는 받지 않는다.
fn attribution_masked(line: &str) -> Option<String> {
    let login = line.strip_prefix(ATTRIBUTION_HEAD)?.strip_suffix(ATTRIBUTION_TAIL)?;
    let ok = (1..=39).contains(&login.len())
        && login.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !login.starts_with('-')
        && !login.ends_with('-')
        && !login.contains("--");
    ok.then(|| format!("{ATTRIBUTION_HEAD}x{ATTRIBUTION_TAIL}"))
}

struct Scanner {
    rules: Rules,
    terms: Vec<String>,
    found: BTreeSet<(String, usize, String)>,
}

impl Scanner {
    fn text(&mut self, label: &str, lineno: usize, s: &str) {
        for name in GENERIC {
            if self.rules.hit(name, s) {
                self.found.insert((label.to_owned(), lineno, name.to_owned()));
            }
        }
        let low = py::casefold(&engram_core::nfc(s));
        if self.terms.iter().any(|t| low.contains(t.as_str())) {
            self.found.insert((label.to_owned(), lineno, "denylist".to_owned()));
        }
    }

    fn file(&mut self, path: &str, lines: &[(usize, String)]) {
        self.text(path, 0, path);
        for (n, s) in lines {
            self.text(path, *n, s);
        }
    }
}

fn git_raw(args: &[&str], input: Option<&[u8]>) -> Result<(bool, Vec<u8>, Vec<u8>), Halt> {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotepath=false"]).args(args);
    let out = match input {
        None => cmd.output(),
        Some(data) => {
            use std::io::Write;
            use std::process::Stdio;
            let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(crash)?;
            let mut stdin = child.stdin.take().ok_or_else(|| crash("git stdin"))?;
            let data = data.to_vec();
            let writer = std::thread::spawn(move || stdin.write_all(&data));
            let got = child.wait_with_output();
            let _ = writer.join();
            got
        }
    }
    .map_err(crash)?;
    Ok((out.status.success(), out.stdout, out.stderr))
}

fn git(args: &[&str]) -> Result<Vec<u8>, Halt> {
    let (ok, stdout, stderr) = git_raw(args, None)?;
    if !ok {
        let why: String = py::strip(&String::from_utf8_lossy(&stderr)).chars().take(200).collect();
        return Err(Halt::Usage(format!("git {} 실패: {why}", args.first().unwrap_or(&""))));
    }
    Ok(stdout)
}

/// `bytes.decode()`. 깨지면 `Crash` 다.
fn utf8(raw: &[u8]) -> Result<String, Halt> {
    String::from_utf8(raw.to_vec()).map_err(|_| crash("UnicodeDecodeError"))
}

fn load_denylist() -> Result<Vec<String>, Halt> {
    let src = match std::env::var("ENGRAM_DENYLIST").ok().filter(|s| !s.is_empty()) {
        Some(s) => s,
        None => py::strip(&utf8(&git_raw(&["config", "--get", "engram.denylist"], None)?.1)?).to_owned(),
    };
    if src.is_empty() {
        return Ok(Vec::new());
    }
    let p = engram_core::expand(&src);
    let files: Vec<PathBuf> = if p.is_dir() {
        // pathlib glob("*.txt"): 숨은 파일과 폴더도 고르고 대소문자를 가린다
        let mut v: Vec<PathBuf> = std::fs::read_dir(&p)
            .map(|r| {
                r.flatten().map(|e| e.path()).filter(|f| f.file_name().is_some_and(|n| n.to_string_lossy().ends_with(".txt"))).collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    } else {
        vec![p.clone()]
    };
    if !p.exists() || files.is_empty() {
        return Err(Halt::Usage("금지어 목록을 찾지 못했다(ENGRAM_DENYLIST 또는 engram.denylist 확인)".to_owned()));
    }
    let mut terms = BTreeSet::new();
    for f in files {
        let text = std::fs::read(&f).map_err(|e| crash(format!("{}: {e}", f.display())))?;
        for line in utf8(&text)?.split('\n') {
            let t = py::strip(line);
            if !t.is_empty() && !t.starts_with('#') {
                terms.insert(py::casefold(&engram_core::nfc(t)));
            }
        }
    }
    Ok(terms.into_iter().collect())
}

fn split_lines(s: &str) -> Vec<String> {
    s.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned()).collect()
}

fn numbered(blob: &[u8]) -> Vec<(usize, String)> {
    if blob[..blob.len().min(8000)].contains(&0) {
        return Vec::new(); // 바이너리는 이름만 본다
    }
    split_lines(&String::from_utf8_lossy(blob)).into_iter().enumerate().map(|(i, l)| (i + 1, l)).collect()
}

/// `(경로, blob id)`. 서브모듈은 뺀다.
fn index_entries() -> Result<Vec<(String, String)>, Halt> {
    let raw = git(&["ls-files", "-z", "-s"])?;
    let mut out = Vec::new();
    for rec in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let Some(tab) = rec.iter().position(|b| *b == b'\t') else { continue };
        let meta = String::from_utf8_lossy(&rec[..tab]);
        let mut parts = meta.split_whitespace();
        let (Some(mode), Some(sha)) = (parts.next(), parts.next()) else { continue };
        if mode != "160000" {
            out.push((engram_core::nfc(&utf8(&rec[tab + 1..])?), sha.to_owned()));
        }
    }
    Ok(out)
}

fn read_blobs(shas: &[&str]) -> Result<Vec<Vec<u8>>, Halt> {
    let input: String = shas.iter().map(|s| format!("{s}\n")).collect();
    let (ok, data, _) = git_raw(&["cat-file", "--batch"], Some(input.as_bytes()))?;
    if !ok {
        return Err(crash("CalledProcessError: git cat-file"));
    }
    let (mut pos, mut out) = (0, Vec::new());
    for _ in shas {
        let nl = data[pos..].iter().position(|b| *b == b'\n').map(|i| pos + i).ok_or_else(|| crash("cat-file"))?;
        let head = String::from_utf8_lossy(&data[pos..nl]);
        let size: usize = head.split_whitespace().nth(2).and_then(|s| s.parse().ok()).ok_or_else(|| crash("cat-file"))?;
        out.push(data.get(nl + 1..nl + 1 + size).ok_or_else(|| crash("cat-file"))?.to_vec());
        pos = nl + 1 + size + 1;
    }
    Ok(out)
}

fn scan_index(sc: &mut Scanner, only: Option<&HashSet<String>>) -> Result<(), Halt> {
    let entries = index_entries()?;
    let entries: Vec<&(String, String)> = entries.iter().filter(|e| only.is_none_or(|o| o.contains(&e.0))).collect();
    let blobs = read_blobs(&entries.iter().map(|e| e.1.as_str()).collect::<Vec<_>>())?;
    for (e, blob) in entries.iter().zip(blobs) {
        sc.file(&e.0, &numbered(&blob));
    }
    Ok(())
}

fn staged_paths() -> Result<HashSet<String>, Halt> {
    let raw = git(&["diff", "--cached", "--name-only", "-z", "--diff-filter=ACMR"])?;
    raw.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| utf8(p).map(|s| engram_core::nfc(&s))).collect()
}

/// `git show -U0` 패치에서 `[(경로, [(줄 번호, 더한 글)])]`. 경로는 처음 나온 순서다.
fn added_lines(patch: &str) -> Vec<(String, Vec<(usize, String)>)> {
    let hunk = Regex::new(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@").ok();
    let mut out: Vec<(String, Vec<(usize, String)>)> = Vec::new();
    let (mut path, mut n, mut header): (Option<String>, usize, bool) = (None, 0, false);
    for line in split_lines(patch) {
        if line.starts_with("diff --git ") {
            header = true;
            path = None;
        } else if header && line.starts_with("+++ ") {
            let t = &line[4..];
            path = if t == "/dev/null" { None } else { Some(engram_core::nfc(&t.trim_matches('"').chars().skip(2).collect::<String>())) };
            if let Some(p) = &path
                && !out.iter().any(|(q, _)| q == p)
            {
                out.push((p.clone(), Vec::new()));
            }
        } else if line.starts_with("@@") {
            header = false;
            n = hunk.as_ref().and_then(|h| h.captures(&line)).and_then(|m| m[1].parse().ok()).unwrap_or(0);
        } else if !header && path.is_some() && line.starts_with('+') {
            if let Some((_, lines)) = out.iter_mut().find(|(q, _)| Some(q) == path.as_ref()) {
                lines.push((n, line[1..].to_owned()));
            }
            n += 1;
        }
    }
    out
}

fn author_ok(author: &str) -> bool {
    let a = author.trim().to_lowercase();
    a.ends_with(NOREPLY_AUTHOR) || a == AGENT_AUTHOR
}

/// `remotes` 가 참이면(pre-push) 원격에 이미 있는 커밋(origin/main 에 들어간 머지 커밋 등)은 어느 범위든 빼고 본다.
/// 범위 밑바닥이 옛 원격 브랜치 머리라 main 을 합친 브랜치가 main 의 옛 커밋을 새것으로 보던 문제를 막는다.
/// 거짓이면(--commits, 머지 입구) 범위 그대로 본다. 이미 밀어 올린 PR 커밋도 main 에 들어가기 전에 여기서 걸린다.
fn scan_push(sc: &mut Scanner, rng: &str, remotes: bool) -> Result<(), Halt> {
    let mut args = vec!["rev-list", "--reverse", rng];
    if remotes {
        args.extend(["--not", "--remotes"]);
    }
    args.push("--");
    let commits = utf8(&git(&args)?)?;
    for c in py::split(&commits) {
        let short: String = c.chars().take(12).collect();
        let label = format!("commit {short}");
        let shown = String::from_utf8_lossy(&git(&["show", "-s", "--format=%ae%x00%B", c])?).into_owned();
        let (author, body) = shown.split_once('\0').ok_or_else(|| crash("ValueError: not enough values to unpack"))?;
        if !author_ok(author) {
            sc.found.insert((label.clone(), 0, "author-email".to_owned()));
        }
        for (i, s) in split_lines(body).iter().enumerate() {
            sc.text(&label, i + 1, s);
        }
        let patch =
            git(&["show", "--format=", "-p", "-U0", "--no-color", "--no-ext-diff", "--no-renames", "--diff-merges=first-parent", c])?;
        for (path, lines) in added_lines(&String::from_utf8_lossy(&patch)) {
            sc.file(&path, &lines);
        }
    }
    Ok(())
}

enum Mode {
    Tracked,
    Staged,
    Push(String),
    Commits(String),
    Stdin,
    PrText,
}

/// argparse 의 꼭 하나 고르는 묶음. 줄인 플래그도 받는다.
fn mode(args: &[String]) -> Result<Option<Mode>, String> {
    let mut got: Option<(String, Mode)> = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if arg == "-h" || arg == "--help" {
            return Ok(None);
        }
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_owned(), Some(v.to_owned())),
            _ => (arg.clone(), None),
        };
        let full = ["--tracked", "--staged", "--push", "--commits", "--stdin", "--pr-text"]
            .into_iter()
            .filter(|f| name.len() > 2 && f.starts_with(&name))
            .collect::<Vec<_>>();
        let [flag] = full.as_slice() else { return Err(format!("unrecognized arguments: {arg}")) };
        let m = match *flag {
            "--tracked" => Mode::Tracked,
            "--staged" => Mode::Staged,
            "--stdin" => Mode::Stdin,
            "--pr-text" => Mode::PrText,
            "--push" => Mode::Push(inline.or_else(|| it.next().cloned()).ok_or("argument --push: expected one argument")?),
            _ => Mode::Commits(inline.or_else(|| it.next().cloned()).ok_or("argument --commits: expected one argument")?),
        };
        if let Some((prev, _)) = &got
            && prev != flag
        {
            return Err(format!("argument {flag}: not allowed with argument {prev}"));
        }
        got = Some(((*flag).to_owned(), m));
    }
    got.map(|g| Some(g.1))
        .ok_or_else(|| "one of the arguments --tracked --staged --push --commits --stdin --pr-text is required".to_owned())
}

fn run(m: Mode) -> Result<BTreeSet<(String, usize, String)>, Halt> {
    let top = utf8(&git(&["rev-parse", "--show-toplevel"])?)?;
    std::env::set_current_dir(Path::new(py::strip(&top))).map_err(crash)?;
    let rules = Rules::new().map_err(crash)?;
    let mut sc = Scanner { rules, terms: load_denylist()?, found: BTreeSet::new() };
    match m {
        Mode::Tracked => scan_index(&mut sc, None)?,
        Mode::Staged => {
            let only = staged_paths()?;
            scan_index(&mut sc, Some(&only))?;
        }
        Mode::Push(rng) => scan_push(&mut sc, &rng, true)?,
        Mode::Commits(rng) => scan_push(&mut sc, &rng, false)?,
        Mode::Stdin | Mode::PrText => {
            let pr = matches!(m, Mode::PrText);
            let mut raw = Vec::new();
            std::io::Read::read_to_end(&mut std::io::stdin(), &mut raw).map_err(crash)?;
            for (i, s) in split_lines(&utf8(&raw)?).iter().enumerate() {
                // 1줄은 제목, 2줄은 본문 첫 줄이다. 출처 주석은 그 자리에서만 로그인을 가린다
                match (pr && i == 1).then(|| attribution_masked(s)).flatten() {
                    Some(masked) => sc.text("stdin", i + 1, &masked),
                    None => sc.text("stdin", i + 1, s),
                }
            }
        }
    }
    Ok(sc.found)
}

fn main() -> ExitCode {
    let m = match mode(&engram_ops::args()) {
        Ok(Some(m)) => m,
        Ok(None) => {
            out(USAGE);
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            err(&format!("{USAGE}\ncheck-boundary: error: {e}"));
            return ExitCode::from(2);
        }
    };
    match run(m) {
        Err(Halt::Usage(e)) => {
            err(&format!("check-boundary: {e}"));
            ExitCode::from(2)
        }
        Err(Halt::Crash(e)) => {
            err(&format!("check-boundary: {e}"));
            ExitCode::from(1)
        }
        Ok(found) => {
            let lines: Vec<String> = found.iter().map(|(label, n, rule)| format!("{label}:{n}: {rule}")).collect();
            let summary =
                (!found.is_empty()).then(|| format!("check-boundary: 위반 {}건. 경계 규칙은 README 의 「경계 검사」를 본다.", found.len()));
            // 터미널이 아니면 요약 줄을 먼저 낸다. 훅처럼 둘을 한 곳에 받으면 stderr 줄이 먼저다
            // SAFETY: isatty 는 파일 번호만 본다
            let tty = unsafe { libc::isatty(1) } == 1;
            if !tty && let Some(s) = &summary {
                err(s);
            }
            for l in &lines {
                out(l);
            }
            if tty && let Some(s) = &summary {
                err(s);
            }
            ExitCode::from(u8::from(!found.is_empty()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_like_python() {
        // 견본은 지어낸 값이다. 이 파일이 경계 검사에 걸리지 않게 조각을 이어 만든다
        let r = Rules::new().unwrap();
        let (users, com, ts, at) = ("/Us".to_owned() + "ers/", "co".to_owned() + "m.", ".t".to_owned() + "s.net", "@");
        assert!(r.hit("home-path", &format!("cd {users}alice/engram")) && !r.hit("home-path", &format!("cd {users}YOURNAME/engram")));
        assert!(
            r.hit("launchd-label", &format!("label {com}acme.engram"))
                && !r.hit("launchd-label", &format!("label {com}example.engram and github.{com}mirror"))
        );
        assert!(
            r.hit("tailnet-host", &format!("open http://box.tail1234{ts}/"))
                && !r.hit("tailnet-host", &format!("open http://box.example{ts}/"))
        );
        assert!(!r.hit("tailnet-host", &format!("a{ts}가")) && r.hit("tailnet-host", &format!("a{ts}{ts}X a.T{}", "S.NET")));
        let ip = |rest: &str| format!("10{}{rest}", "0.");
        assert!(cgnat(&format!("listen {}.", ip("101.2.3"))) && !cgnat(&format!("listen {}, net {}/10", ip("63.2.3"), ip("64.0.0"))));
        assert!(!cgnat(&ip("64.01.2")) && !cgnat(&ip("101.2.3.4")));
        assert!(r.hit("email", &format!("mail alice{at}corp.co.kr")));
        assert!(!r.hit(
            "email",
            &format!("mail a{at}example.com, 1+x{at}users.noreply.github.com, noreply{at}anthropic.com, postgresql{at}18.plist")
        ));
        assert!(age_key(&format!("key age1{}", "q".repeat(58))) && !age_key("key age1…") && !age_key(&format!("age1{}", "q".repeat(59))));
        let secret = |n: usize| format!("key AGE-SECRET-KEY-1{}", "Q".repeat(n));
        assert!(age_secret(&secret(58)) && !age_secret(&secret(59)) && !age_secret("key AGE-SECRET-KEY-1…"));
        assert!(!age_secret(&format!("key AGE-SECRET-KEY-1{}", "b".repeat(58))), "bech32 대문자만");
        let tok = |n: usize| format!("Bearer egt_{}", "0a".repeat(n));
        assert!(bot_token(&tok(32)) && !bot_token(&tok(31)) && !bot_token(&format!("{}a", tok(32))) && !bot_token("egt_ 만"));
        let home = "/ho".to_owned() + "me/";
        assert!(r.hit("home-path", &format!("cd {home}alice/x")) && r.hit("home-path", &format!("PATH=/bin:{home}alice/bin")));
        assert!(
            !r.hit("home-path", &format!("cd {home}YOURNAME/x"))
                && !r.hit("home-path", &format!("open https://a.example{home}alice {{site}}{home}x"))
        );
        let (pw, pg) = ("pass".to_owned() + "word", "postgres".to_owned() + "://app");
        for bad in [format!("{pw} = \"hunter2\""), format!("export PG{} = hunter2", pw.to_uppercase()), format!("url = {pg}:hunter2@db/x")]
        {
            assert!(r.hit("password", &bad), "{bad}");
        }
        for good in [
            format!("{pw}_file = \"~/.secrets/app.pw\""),
            format!("{pw} = \"$PW\""),
            format!("create role app login {pw} :'pw';"),
            format!("!stored.contains(\"{pw}=\") && x"),
            format!("url = {pg}@db/x {pg}:$PW@db/x"),
        ] {
            assert!(!r.hit("password", &good), "{good}");
        }
    }
}
