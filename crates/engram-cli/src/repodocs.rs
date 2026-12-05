//! 저장소 문서 규칙. 어떤 AI가 불러도 결과가 같게 모델을 쓰지 않는다.
//!
//! ```text
//! engram-cli repo-docs check [경로] [--contract]   규칙 검사. 종료 0 통과, 1 위반
//! engram-cli repo-docs contract <저장소>           새 worktree에 계약 블록을 넣고 커밋까지
//! engram-cli repo-docs list                        저장소마다 계약과 구조 문서가 있는지
//! engram-cli repo-docs guide                       문서 정리 지시문
//! ```
//!
//! 계약 글의 정본은 이 파일이다. 저장소의 글은 이 명령이 넣는다. 저장소 표(`repo-docs.json`)는 dotfiles 에 둔다.
//! 이 저장소는 공개라 비공개 저장소 이름을 여기 적지 않는다.
//! 개발 화면(`/dev`)은 같은 `check` 를 원격 기본 브랜치의 git 기록(`Git`)에 돌린다.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::time::Duration;

use engram_core::json::{self, Value};
use engram_core::proc;
use regex::Regex;
use regex::bytes::Regex as BytesRegex;

pub const CONTRACT: &str = r#"<!-- repo-docs:contract v1 -->

## 문서와 일 (모든 AI 공통)

이 블록이 이 파일의 다른 문장보다 우선한다. 볼트에 쓰라는 문장이 있으면 따르지 않는다. 아래 `docs/`는 이 파일이 있는 폴더 기준이다.

- 앞으로 할 일, 진행, 인계: Engram 작업판에 쓴다. `~/engram/current/engram-cli work start --actor <이름표>`로 시작한다. 이름표는 claude-code, codex, cursor, grok-build다. 명령이 없는 환경이면 PR 본문에 남긴다.
- 왜 그랬나, 겪고 배운 것: `docs/decisions/YYYY-MM-DD-제목.md`에 한 건 한 파일로 쓴다. 뒤집을 때는 옛 파일을 고치지 않고 새 파일에 `대체:`로 적는다.
- 지금 구조: `docs/architecture.md`. 구조를 바꾼 PR에서 함께 고친다.
- 운영 절차: `docs/runbooks/`. 설계와 계획: `docs/design/`, `docs/plans/`.
- 변경 이력은 쓰지 않는다. 커밋과 PR이 정본이다. `docs/roadmap/`은 생성물이다.
- `docs/history/`와 `docs/superpowers/`는 옛 기록이다. 지금 사실의 근거로 쓰지 않는다.
- 비밀값은 어떤 문서에도 쓰지 않는다.
- PR 전에 `~/dotfiles/scripts/repo-docs check`를 돌린다. 이 명령이 없는 환경이면 건너뛴다.

<!-- /repo-docs:contract -->"#;

pub const CONTRACT_PUBLIC: &str = r#"<!-- repo-docs:contract-public v1 -->

## 문서

이 저장소에는 개발 문서를 커밋하지 않는다. `docs/`에 새 문서를 쓰지 말고, 작업을 맡긴 사람에게 어디에 남길지 묻는다.

<!-- /repo-docs:contract-public -->"#;

pub const GUIDE: &str = r#"# 저장소 문서 정리 지시문

어떤 AI든 이 순서대로 한다. 판단이 갈리면 코드를 믿는다.

## 시작

~/engram/current/engram-cli work start --actor <이름표>
~/engram/current/engram-cli work claim <id> --actor <이름표> --ttl 4h --text "시작한다"

origin 의 기본 브랜치에서 새 브랜치와 worktree를 만든다. 사용자의 체크아웃을 건드리지 않는다.

## 할 일

1. 코드를 읽고 docs/architecture.md 를 쓴다. 절은 무엇, 구성, 자료 흐름, 바깥 연결, 배포, 고칠 때 볼 곳이고 150줄 이하다. docs/history/ 는 참고만 하고 코드와 다르면 코드를 따른다.
2. docs/history/ 의 Decisions, Error-Log, Changelog 에서 지금도 유효한 결정과 교훈만 docs/decisions/ 로 옮긴다. 되돌리기 비싸거나, 코드만 봐서는 이유를 모르거나, 사용자가 정했거나, 사고에서 배운 것만 쓴다.
3. docs/history/ 의 현행 문서를 옮긴다. 이것이 유일한 현행본일 수 있으니 빠뜨리지 않는다.
   - 현행 스펙, specs, PRD: docs/design/
   - Operations, Runbook, 환경 셋업: docs/runbooks/
   - Methodology: 저장소 고유 규칙이면 CLAUDE.md, 아니면 그대로 둔다
   - Research: 그대로 둔다. 결론은 docs/decisions/ 로
4. docs/history/ 의 Tasks, Roadmap 미완 항목을 코드와 git에 대조해 세 갈래로 나눈다.
   - 끝남: 버린다.
   - 유효: 담당을 정하지 않고 work plan 으로 올린다.
   - 불분명: 올리지 않고 그대로 둔다. 사용자의 결정이 필요한 일도 여기다. 막힘을 만들지 않는다.
5. CLAUDE.md 와 AGENTS.md 에서 볼트를 가리키는 문장을 지운다.
6. 저장소에 포매터가 있으면 새로 쓴 문서에 돌린다. 예: prettier --write. CI가 형식을 검사하는 저장소가 있다.
7. ~/dotfiles/scripts/repo-docs check 가 종료 0이 될 때까지 고친다.

## 결정 파일 서식

docs/decisions/YYYY-MM-DD-제목.md 에 쓴다.

# 제목

- 날짜: YYYY-MM-DD
- 작성: [코덱스]
- 종류: 결정 또는 교훈
- 상태: 현행 또는 대체됨: <파일>

## 상황

## 정한 것

## 고르지 않은 것

작성 라벨은 [클로드코드], [지피티], [코덱스], [커서], [그록] 이다.

## 끝

PR을 열고 본문에 끝남, 유효, 불분명의 개수를 적는다. 머지는 하지 않는다.

~/engram/current/engram-cli work post <id> --actor <이름표> --text "PR 을 열었다" --pr <주소>
"#;

pub const BRANCH: &str = "claude/repo-docs-contract";
pub const COMMIT: &str = "docs: 모든 AI 공통 문서 규칙을 넣는다";

const USAGE: &str = "usage: engram-cli repo-docs check [경로] [--contract]
       engram-cli repo-docs contract <저장소> [--trailer 글] [--branch 이름] [--dev 폴더] [--table 파일]
       engram-cli repo-docs list [--dev 폴더] [--table 파일]
       engram-cli repo-docs guide";
const DEV: &str = "~/Documents/Dev";
const TABLE: &str = "~/dotfiles/scripts/repo-docs.json";
const ARCH: &str = "docs/architecture.md";
const ARCH_LINES: usize = 150;
const SECTIONS: [&str; 6] = ["무엇", "구성", "자료 흐름", "바깥 연결", "배포", "고칠 때 볼 곳"];
const OLD_RECORDS: [&str; 2] = ["history", "superpowers"];
/// 링크가 돌고 돌면 이만큼 따라간 뒤 없는 것으로 본다.
const HOPS: usize = 40;
const READ_SECONDS: u64 = 30;

fn re(p: &str) -> Regex {
    Regex::new(p).expect("고정 정규식")
}

// 역참조(`\1`)는 이 정규식 엔진에 없어 두 판을 나란히 적는다.
static BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?s)<!-- repo-docs:contract v\d+ -->.*?<!-- /repo-docs:contract -->|<!-- repo-docs:contract-public v\d+ -->.*?<!-- /repo-docs:contract-public -->",
    )
});
static VAULT: LazyLock<Regex> = LazyLock::new(|| re(r"볼트"));
static SECTION: LazyLock<Vec<(&str, Regex)>> =
    LazyLock::new(|| SECTIONS.iter().map(|s| (*s, re(&format!(r"(?m)^#+\s*{}\s*$", regex::escape(s))))).collect());
static DECISION_NAME: LazyLock<Regex> = LazyLock::new(|| re(r"^\d{4}-\d{2}-\d{2}-.+\.md$"));
static DECISION_HEAD: LazyLock<[Regex; 4]> = LazyLock::new(|| {
    [
        re(r"(?m)^- 날짜: \d{4}-\d{2}-\d{2}$"),
        re(r"(?m)^- 작성: \[(클로드코드|지피티|코덱스|커서|그록)\]$"),
        re(r"(?m)^- 종류: (결정|교훈)$"),
        re(r"(?m)^- 상태: (현행|대체됨: .+)$"),
    ]
});
static MARK: LazyLock<Regex> = LazyLock::new(|| re(r"`([^`\n]+)`"));
static LINE_MARK: LazyLock<Regex> = LazyLock::new(|| re(r":\d+(-\d+)?$"));
static NOT_PATH: LazyLock<Regex> = LazyLock::new(|| re(r"\s|[$*<>{}()]"));
static CHANGELOG: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(\d+\.\s*)?change-?log.*$"));
static BLANKS: LazyLock<Regex> = LazyLock::new(|| re(r"\n\s*\n"));
// 바이트로 본다. 앞 글자 조건(뒤돌아보기)은 「맨 앞이거나 영숫자가 아닌 바이트」로 적었다.
static SECRETS: LazyLock<Vec<(&str, BytesRegex)>> = LazyLock::new(|| {
    [
        ("API 키", r"(?:^|[^A-Za-z0-9])sk-[A-Za-z0-9_-]{20,}"),
        ("GitHub 토큰", r"gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}"),
        ("AWS 키", r"AKIA[0-9A-Z]{16}"),
        ("Slack 토큰", r"xox[baprs]-[0-9A-Za-z-]{10,}"),
        ("개인 키", r"-----BEGIN [A-Z ]*PRIVATE KEY"),
        ("JWT", r"eyJ[A-Za-z0-9_-]{20,}\.eyJ"),
        ("Google 키", r"AIza[0-9A-Za-z_-]{30,}"),
    ]
    .map(|(name, p)| (name, BytesRegex::new(&format!("(?-u){p}")).expect("고정 정규식")))
    .into()
});

/// 사용자의 판단이 필요해 멈춘다. 명령은 「멈춤: 까닭」을 찍고 종료 2 로 끝난다.
#[derive(Debug)]
pub struct Stop(pub String);

/// 검사가 읽는 자리. 경로는 모두 검사 단위(`AGENTS.md` 가 있는 폴더) 기준이다.
pub trait Tree {
    /// 파일의 바이트. 링크를 따라간다. 파일이 아니거나 못 읽으면 None.
    fn bytes(&self, rel: &str) -> Option<Vec<u8>>;
    /// 링크를 따라가 파일이면 참.
    fn is_file(&self, rel: &str) -> bool;
    /// 단위 기준(`top` 이 거짓) 또는 저장소 맨 위 기준으로 파일이나 폴더가 있으면 참.
    fn exists(&self, rel: &str, top: bool) -> bool;
    /// `dir` 아래 모든 파일. 링크한 파일은 넣고 링크한 폴더 안으로는 들어가지 않는다. 정렬한다.
    fn files(&self, dir: &str) -> Vec<String>;
    /// 링크를 푼 자리. 같은 파일을 두 이름으로 두 번 읽지 않으려고 쓴다.
    fn real(&self, rel: &str) -> String;
}

/// 폴더 그대로. PR 전에 작업 중인 사본을 볼 때 쓴다.
pub struct Disk {
    unit: PathBuf,
    top: PathBuf,
}

impl Disk {
    pub fn new(unit: &Path) -> Disk {
        let top = git_text(unit, &["rev-parse", "--show-toplevel"]).map(|t| PathBuf::from(t.trim()));
        Disk { unit: unit.to_owned(), top: top.unwrap_or_else(|| unit.to_owned()) }
    }
}

impl Tree for Disk {
    fn bytes(&self, rel: &str) -> Option<Vec<u8>> {
        std::fs::read(self.unit.join(rel)).ok()
    }

    fn is_file(&self, rel: &str) -> bool {
        self.unit.join(rel).is_file()
    }

    fn exists(&self, rel: &str, top: bool) -> bool {
        if top { &self.top } else { &self.unit }.join(rel).exists()
    }

    fn files(&self, dir: &str) -> Vec<String> {
        fn walk(unit: &Path, rel: &str, out: &mut Vec<String>) {
            let Ok(dir) = std::fs::read_dir(unit.join(rel)) else { return };
            for f in dir.flatten() {
                let child = format!("{rel}/{}", f.file_name().to_string_lossy());
                // file_type 은 링크를 따라가지 않는다. 링크한 폴더는 is_file 도 거짓이라 빠진다
                if f.file_type().is_ok_and(|t| t.is_dir()) {
                    walk(unit, &child, out);
                } else if f.path().is_file() {
                    out.push(child);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.unit, dir, &mut out);
        out.sort();
        out
    }

    fn real(&self, rel: &str) -> String {
        let path = self.unit.join(rel);
        std::fs::canonicalize(&path).unwrap_or(path).to_string_lossy().into_owned()
    }
}

/// 커밋 하나의 기록. 개발 화면이 원격 기본 브랜치를 볼 때와 `list` 가 쓴다. 폴더를 건드리지 않는다.
#[derive(Clone)]
pub struct Git {
    top: PathBuf,
    /// 저장소 맨 위에서 단위까지. 빈 글자거나 `/` 로 끝난다(`git rev-parse --show-prefix`).
    unit: String,
    /// 경로 → (링크인가, 개체 이름). 하위 모듈은 폴더로 친다.
    blobs: HashMap<String, (bool, String)>,
    dirs: HashSet<String>,
}

/// `a/./b/../c` 를 `a/c` 로. 맨 위를 넘어가면 None.
fn norm(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

impl Git {
    /// `rev` 가 가리키는 커밋을 읽는다. 커밋이 없으면 None.
    pub fn new(top: &Path, rev: &str, unit: &str) -> Option<Git> {
        let raw = git_bytes(top, &["ls-tree", "-r", "-z", "--full-tree", rev])?;
        let (mut blobs, mut dirs) = (HashMap::new(), HashSet::new());
        for rec in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
            let rec = String::from_utf8_lossy(rec);
            let (meta, path) = rec.split_once('\t')?;
            let meta: Vec<&str> = meta.split(' ').collect();
            let [mode, kind, sha] = meta[..] else { return None };
            if kind == "blob" {
                blobs.insert(path.to_owned(), (mode == "120000", sha.to_owned()));
            } else {
                dirs.insert(path.to_owned());
            }
            let mut parent = path;
            while let Some((up, _)) = parent.rsplit_once('/') {
                dirs.insert(up.to_owned());
                parent = up;
            }
        }
        Some(Git { top: top.to_owned(), unit: unit.to_owned(), blobs, dirs })
    }

    // ponytail: 파일마다 git 을 한 번 부른다. 문서가 많은 저장소는 처음 2.5초 걸린다.
    // 화면은 원격 커밋이 바뀔 때만 다시 읽는다. 더 느려지면 `cat-file --batch` 한 번으로 읽는다.
    fn blob(&self, sha: &str) -> Option<Vec<u8>> {
        git_bytes(&self.top, &["cat-file", "blob", sha])
    }

    /// 링크를 따라간 경로(맨 위 기준). 돌고 도는 링크나 바깥을 가리키는 링크는 None.
    fn follow(&self, path: &str) -> Option<String> {
        let mut path = norm(path)?;
        for _ in 0..=HOPS {
            let Some((true, sha)) = self.blobs.get(&path) else { return Some(path) };
            let target = String::from_utf8(self.blob(sha)?).ok()?;
            let target = target.trim();
            if target.starts_with('/') {
                return None;
            }
            let parent = path.rsplit_once('/').map_or("", |(p, _)| p);
            path = norm(&format!("{parent}/{target}"))?;
        }
        None
    }

    /// 단위 기준 경로의 파일 개체.
    fn file(&self, rel: &str) -> Option<&str> {
        match self.blobs.get(&self.follow(&format!("{}{rel}", self.unit))?) {
            Some((false, sha)) => Some(sha),
            _ => None,
        }
    }
}

impl Tree for Git {
    fn bytes(&self, rel: &str) -> Option<Vec<u8>> {
        self.blob(self.file(rel)?)
    }

    fn is_file(&self, rel: &str) -> bool {
        self.file(rel).is_some()
    }

    fn exists(&self, rel: &str, top: bool) -> bool {
        let base = if top { "" } else { &self.unit };
        self.follow(&format!("{base}{rel}")).is_some_and(|p| p.is_empty() || self.dirs.contains(&p) || self.blobs.contains_key(&p))
    }

    fn files(&self, dir: &str) -> Vec<String> {
        let under = format!("{}{dir}/", self.unit);
        let mut out: Vec<String> = self
            .blobs
            .keys()
            .filter(|p| p.starts_with(&under))
            .map(|p| p[self.unit.len()..].to_owned())
            .filter(|rel| self.is_file(rel))
            .collect();
        out.sort();
        out
    }

    fn real(&self, rel: &str) -> String {
        let path = format!("{}{rel}", self.unit);
        self.follow(&path).unwrap_or(path)
    }
}

fn git_bytes(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = proc::run(Command::new("git").arg("-C").arg(dir).args(args), Duration::from_secs(READ_SECONDS)).ok()?;
    out.status.success().then_some(out.stdout)
}

fn git_text(dir: &Path, args: &[&str]) -> Option<String> {
    String::from_utf8(git_bytes(dir, args)?).ok()
}

/// `read_text(encoding="utf-8")`. 줄바꿈을 `\n` 하나로 바꾼다. 못 읽거나 UTF-8 이 아니면 None.
fn read(t: &dyn Tree, rel: &str) -> Option<String> {
    proc::text(&t.bytes(rel)?)
}

/// 빈 줄만 다른 블록은 같은 판이다. 포매터가 주석 앞뒤에 빈 줄을 요구한다.
fn squeeze(text: &str) -> String {
    BLANKS.replace_all(text, "\n").into_owned()
}

/// 마지막 확장자를 뗀 이름(`Path.stem`). 앞쪽 점은 확장자로 치지 않는다.
fn stem(name: &str) -> &str {
    let bare = name.trim_start_matches('.');
    bare.rfind('.').map_or(name, |i| &name[..name.len() - (bare.len() - i)])
}

fn vault_problems(t: &dyn Tree) -> Vec<String> {
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    for name in ["CLAUDE.md", "AGENTS.md"] {
        if t.is_file(name) && seen.insert(t.real(name)) {
            match read(t, name) {
                None => out.push(format!("{name}: UTF-8로 읽을 수 없다")),
                Some(text) if VAULT.is_match(&BLOCK.replace_all(&text, "")) => out.push(format!("{name}: 볼트를 가리키는 문장이 있다")),
                Some(_) => {}
            }
        }
    }
    out
}

/// 패키지 이름, 주소, 자리표시 경로를 경로로 오해하면 쓸 수 없는 검사가 된다.
fn is_path(mark: &str) -> bool {
    let rel = LINE_MARK.replace(mark, "");
    rel.contains('/') && !rel.contains(':') && !NOT_PATH.is_match(&rel) && !rel.starts_with(['/', '~', '-', '@'])
}

fn architecture_problems(t: &dyn Tree) -> Vec<String> {
    if !t.is_file(ARCH) {
        return vec![format!("{ARCH} 가 없다")];
    }
    let Some(text) = read(t, ARCH) else { return vec![format!("{ARCH}: UTF-8로 읽을 수 없다")] };
    let mut out = Vec::new();
    if text.matches('\n').count() > ARCH_LINES {
        out.push(format!("{ARCH} 가 {ARCH_LINES}줄을 넘는다"));
    }
    out.extend(SECTION.iter().filter(|(_, p)| !p.is_match(&text)).map(|(s, _)| format!("{ARCH} 에 '{s}' 절이 없다")));
    let marks: BTreeSet<&str> = MARK.captures_iter(&text).filter_map(|c| c.get(1)).map(|m| m.as_str()).collect();
    for mark in marks {
        let rel = LINE_MARK.replace(mark, "");
        if is_path(mark) && !t.exists(&rel, false) && !t.exists(&rel, true) {
            out.push(format!("{ARCH} 의 경로가 없다: {rel}"));
        }
    }
    out
}

fn decision_problems(t: &dyn Tree) -> Vec<String> {
    let mut out = Vec::new();
    for rel in t.files("docs/decisions") {
        let name = &rel["docs/decisions/".len()..];
        if name.contains('/') || !name.ends_with(".md") {
            continue;
        }
        if !DECISION_NAME.is_match(name) {
            out.push(format!("결정 파일 이름이 서식과 다르다: {name}"));
        }
        match read(t, &rel) {
            None => out.push(format!("{name}: UTF-8로 읽을 수 없다")),
            Some(text) if !DECISION_HEAD.iter().all(|p| p.is_match(&text)) => out.push(format!("결정 파일 머리말이 서식과 다르다: {name}")),
            Some(_) => {}
        }
    }
    out
}

fn docs_problems(t: &dyn Tree) -> Vec<String> {
    let mut out = Vec::new();
    for rel in t.files("docs") {
        if OLD_RECORDS.contains(&rel["docs/".len()..].split('/').next().unwrap_or("")) {
            continue;
        }
        if CHANGELOG.is_match(stem(rel.rsplit('/').next().unwrap_or(&rel))) {
            out.push(format!("변경 이력은 쓰지 않는다: {rel}"));
        }
        let body = t.bytes(&rel).unwrap_or_default();
        out.extend(SECRETS.iter().filter(|(_, p)| p.is_match(&body)).map(|(name, _)| format!("{rel}: {name} 모양이 있다")));
    }
    out
}

/// 규칙 검사. 빈 목록이면 통과다. `contract_only` 면 계약 블록만 본다.
pub fn check(t: &dyn Tree, contract_only: bool) -> Vec<String> {
    if !t.is_file("AGENTS.md") {
        return vec!["AGENTS.md 가 없다".to_owned()];
    }
    let Some(text) = read(t, "AGENTS.md") else { return vec!["AGENTS.md: UTF-8로 읽을 수 없다".to_owned()] };
    let flat = squeeze(&text);
    let public = flat.contains(&squeeze(CONTRACT_PUBLIC));
    let mut out = Vec::new();
    if !public && !flat.contains(&squeeze(CONTRACT)) {
        out.push("계약 블록이 없거나 현재 판이 아니다".to_owned());
    }
    if contract_only {
        return out;
    }
    out.extend(vault_problems(t));
    if !public {
        out.extend(architecture_problems(t));
        out.extend(decision_problems(t));
        out.extend(docs_problems(t));
    }
    out
}

/// 블록이 있으면 그 자리를 바꾸고, 없으면 맨 뒤에 붙인다.
pub fn put_block(text: &str, block: &str) -> String {
    if BLOCK.is_match(text) {
        BLOCK.replacen(text, 1, regex::NoExpand(block)).into_owned()
    } else if text.trim().is_empty() {
        format!("{block}\n")
    } else {
        format!("{}\n\n{block}\n", text.trim_end())
    }
}

/// 단위의 `AGENTS.md` 에 블록을 넣는다. 링크면 실제 파일에 쓰고, CRLF 파일은 CRLF 그대로 둔다. 바꿨으면 참.
fn write_block(folder: &Path, block: &str) -> Result<bool, Stop> {
    let agents = folder.join("AGENTS.md");
    let target = std::fs::canonicalize(&agents).unwrap_or_else(|_| std::fs::read_link(&agents).map_or(agents.clone(), |t| folder.join(t)));
    let fail = |e: &dyn std::fmt::Display| Stop(format!("{}: {e}", target.display()));
    let old = if target.exists() {
        String::from_utf8(std::fs::read(&target).map_err(|e| fail(&e))?).map_err(|e| fail(&e))?
    } else {
        String::new()
    };
    let new = put_block(&old.replace("\r\n", "\n"), block);
    let new = if old.contains("\r\n") { new.replace('\n', "\r\n") } else { new };
    if new != old {
        std::fs::write(&target, &new).map_err(|e| fail(&e))?;
    }
    Ok(new != old)
}

/// 계약 넣기와 뒷정리의 git. 훅이 오래 걸릴 수 있어 시간을 재지 않는다.
fn git(dir: &Path, args: &[&str]) -> Result<String, Stop> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().map_err(|e| Stop(format!("git {} 실패: {e}", args[0])))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let why = if out.stderr.is_empty() { &out.stdout } else { &out.stderr };
    let why: String = String::from_utf8_lossy(why).trim().chars().take(200).collect();
    Err(Stop(format!("git {} 실패: {why}", args[0])))
}

/// 이 명령이 방금 만든 worktree와 브랜치만 치운다. 다시 돌릴 수 있어야 한다.
fn discard(top: &Path, tree: &Path, branch: &str) {
    let _ = git(top, &["worktree", "remove", "--force", &tree.to_string_lossy()]);
    let _ = git(top, &["branch", "-D", branch]);
}

fn repos(table: &Value) -> Result<&indexmap::IndexMap<String, Value>, Stop> {
    match table {
        Value::Dict(t) => match t.get("repos") {
            Some(Value::Dict(r)) => Ok(r),
            _ => Err(Stop("표에 repos 가 없다".to_owned())),
        },
        _ => Err(Stop("표가 사전이 아니다".to_owned())),
    }
}

fn field<'a>(cfg: &'a Value, key: &str) -> Option<&'a Value> {
    if let Value::Dict(c) = cfg { c.get(key) } else { None }
}

fn base(cfg: &Value) -> String {
    if let Some(Value::Str(b)) = field(cfg, "base") { b.clone() } else { "main".to_owned() }
}

fn units(cfg: &Value) -> Vec<String> {
    match field(cfg, "units") {
        Some(Value::List(u)) => u.iter().filter_map(|u| if let Value::Str(s) = u { Some(s.clone()) } else { None }).collect(),
        _ => vec![".".to_owned()],
    }
}

fn public(cfg: &Value) -> bool {
    matches!(field(cfg, "public"), Some(Value::Bool(true)))
}

/// 새 worktree에 계약 블록을 넣고 커밋까지 한다. 사용자의 체크아웃은 건드리지 않는다. `changed` 나 `same`.
pub fn contract(repo: &str, dev: &Path, table: &Value, trailer: Option<&str>, branch: &str) -> Result<&'static str, Stop> {
    let cfg = repos(table)?.get(repo).ok_or_else(|| Stop(format!("표(repo-docs.json)에 없는 저장소: {repo}")))?;
    let top = dev.join(repo);
    let tree = dev.join("_worktrees").join(format!("{}-docs", repo.replace('/', "-")));
    if tree.exists() {
        return Err(Stop(format!("이미 있다: {}", tree.display())));
    }
    std::fs::create_dir_all(dev.join("_worktrees")).map_err(|e| Stop(e.to_string()))?;
    git(&top, &["fetch", "-q", "origin"])?;
    git(&top, &["worktree", "add", "-q", &tree.to_string_lossy(), "-b", branch, &format!("origin/{}", base(cfg))])?;
    let block = if public(cfg) { CONTRACT_PUBLIC } else { CONTRACT };
    let wrote = (|| {
        let units = units(cfg);
        let gone: Vec<&str> = units.iter().filter(|u| !tree.join(u).is_dir()).map(String::as_str).collect();
        if !gone.is_empty() {
            return Err(Stop(format!("단위 폴더가 없다: {}", gone.join(", "))));
        }
        let mut changed = false;
        for u in &units {
            changed |= write_block(&tree.join(u), block)?;
        }
        if changed {
            git(&tree, &["add", "-A"])?;
            let msg = trailer.map_or(COMMIT.to_owned(), |t| format!("{COMMIT}\n\n{t}"));
            git(&tree, &["commit", "-q", "-m", &msg])?;
        }
        Ok(changed)
    })();
    if !matches!(wrote, Ok(true)) {
        discard(&top, &tree, branch);
    }
    wrote.map(|changed| if changed { "changed" } else { "same" })
}

/// (이름, 계약 있음, 구조 있음, 못 본 까닭). 원격 기본 브랜치를 본다. 못 본 까닭은 저장소가 없거나 원격 브랜치를 받지 않은 것이다.
pub fn listing(dev: &Path, table: &Value) -> Result<Vec<(String, bool, bool, String)>, Stop> {
    let mut rows = Vec::new();
    for (repo, cfg) in repos(table)? {
        let (top, rev) = (dev.join(repo), format!("origin/{}", base(cfg)));
        let tree = if top.is_dir() { Git::new(&top, &format!("{rev}^{{commit}}"), "") } else { None };
        for unit in units(cfg) {
            let name = if unit == "." { repo.clone() } else { format!("{repo}/{unit}") };
            let why = if !top.is_dir() {
                "저장소 없음".to_owned()
            } else if tree.is_none() {
                format!("원격 브랜치 {rev} 를 받지 않음")
            } else {
                String::new()
            };
            let Some(g) = tree.as_ref().filter(|_| why.is_empty()) else {
                rows.push((name, false, false, why));
                continue;
            };
            let at = Git { unit: if unit == "." { String::new() } else { format!("{}/", unit.trim_end_matches('/')) }, ..g.clone() };
            let flat = squeeze(&read(&at, "AGENTS.md").unwrap_or_default());
            let deal = flat.contains(&squeeze(CONTRACT)) || flat.contains(&squeeze(CONTRACT_PUBLIC));
            rows.push((name, deal, at.is_file(ARCH), why));
        }
    }
    Ok(rows)
}

fn home(path: &str) -> PathBuf {
    match (path.strip_prefix('~'), std::env::var_os("HOME")) {
        (Some(rest), Some(h)) if rest.is_empty() || rest.starts_with('/') => PathBuf::from(format!("{}{rest}", h.to_string_lossy())),
        _ => PathBuf::from(path),
    }
}

fn say(text: &str) {
    let _ = writeln!(std::io::stdout().lock(), "{text}");
}

fn usage() -> i32 {
    eprintln!("{USAGE}");
    2
}

/// `engram-cli repo-docs ...`. 종료 0 통과, 1 위반, 2 사용법이 틀렸거나 멈춤.
pub fn main(args: &[String]) -> i32 {
    let Some((cmd, rest)) = args.split_first() else { return usage() };
    if matches!(cmd.as_str(), "-h" | "--help") {
        say(USAGE);
        return 0;
    }
    let allowed: &[&str] = match cmd.as_str() {
        "check" => &["--contract"],
        "contract" => &["--trailer", "--branch", "--dev", "--table"],
        "list" => &["--dev", "--table"],
        "guide" => &[],
        _ => return usage(),
    };
    let (mut pos, mut opts) = (Vec::new(), HashMap::new());
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        if matches!(a.as_str(), "-h" | "--help") {
            say(USAGE);
            return 0;
        }
        if !a.starts_with('-') || a == "-" {
            pos.push(a.as_str());
            continue;
        }
        let (flag, inline) = a.split_once('=').map_or((a.as_str(), None), |(f, v)| (f, Some(v.to_owned())));
        let value = match (allowed.contains(&flag), flag == "--contract", inline) {
            (true, true, None) => String::new(),
            (true, false, Some(v)) => v,
            (true, false, None) => match it.next() {
                Some(v) => v.clone(),
                None => return usage(),
            },
            _ => return usage(),
        };
        opts.insert(flag, value);
    }
    let want = match cmd.as_str() {
        "check" => 0..=1,
        "contract" => 1..=1,
        _ => 0..=0,
    };
    if !want.contains(&pos.len()) {
        return usage();
    }
    let opt = |k: &str, default: &str| home(opts.get(k).map_or(default, String::as_str));
    let table = || {
        let path = opt("--table", TABLE);
        let text = std::fs::read_to_string(&path).map_err(|e| Stop(format!("표를 읽지 못했다: {}: {e}", path.display())))?;
        json::loads(&text).map_err(|e| Stop(format!("표를 읽지 못했다: {}: {e:?}", path.display())))
    };
    let done = match cmd.as_str() {
        "guide" => {
            say(GUIDE);
            Ok(0)
        }
        "check" => {
            let path = PathBuf::from(pos.first().copied().unwrap_or("."));
            let path = std::fs::canonicalize(&path).unwrap_or(path);
            let found = check(&Disk::new(&path), opts.contains_key("--contract"));
            say(&if found.is_empty() { "통과".to_owned() } else { found.join("\n") });
            Ok(i32::from(!found.is_empty()))
        }
        "list" => table().and_then(|t| listing(&opt("--dev", DEV), &t)).map(|rows| {
            for (name, deal, arch, why) in rows {
                let have = |b: bool| if b { "있음" } else { "없음" };
                say(&if why.is_empty() {
                    format!("{name}\t계약 {}\t구조 {}", have(deal), have(arch))
                } else {
                    format!("{name}\t{why}")
                });
            }
            0
        }),
        _ => table().and_then(|t| {
            let branch = opts.get("--branch").map_or(BRANCH, String::as_str);
            contract(pos[0], &opt("--dev", DEV), &t, opts.get("--trailer").map(String::as_str), branch).map(|r| {
                say(r);
                0
            })
        }),
    };
    done.unwrap_or_else(|Stop(why)| {
        eprintln!("멈춤: {why}");
        2
    })
}
