//! 임시 폴더와 임시 git 저장소만 쓴다.
//! 저장소 표(`repo-docs.json`)의 줄 수를 세던 시험은 표와 함께 dotfiles 에 남는다.
//! 계약 넣기는 커밋을 하므로 실행 파일을 띄워 전역 git 설정을 끊고 돌린다.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use engram_cli::repodocs::{self as rd, Disk, Git, Tree};
use engram_core::json;
use engram_testkit::Tmp;

const DECISION: &str = "# 제목\n\n- 날짜: 2026-11-06\n- 작성: [코덱스]\n- 종류: 결정\n- 상태: 현행\n\n## 상황\n";
const ENV: [(&str, &str); 6] = [
    ("GIT_AUTHOR_NAME", "t"),
    ("GIT_AUTHOR_EMAIL", "t@example.test"),
    ("GIT_COMMITTER_NAME", "t"),
    ("GIT_COMMITTER_EMAIL", "t@example.test"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

fn arch() -> String {
    ["무엇", "구성", "자료 흐름", "바깥 연결", "배포", "고칠 때 볼 곳"].map(|n| format!("## {n}\n\n글\n")).join("\n") + "\n"
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").arg("-C").arg(dir).args(args).envs(ENV).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn write(dir: &Path, rel: &str, body: impl AsRef<[u8]>) -> PathBuf {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, body).unwrap();
    path
}

fn link(dir: &Path, rel: &str, target: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(target, path).unwrap();
}

// ---------- Check ----------

struct Unit {
    tmp: Tmp,
    unit: PathBuf,
}

impl Unit {
    fn new() -> Unit {
        let tmp = Tmp::new("repodocs");
        let unit = tmp.join("unit");
        write(&unit, "AGENTS.md", format!("# 규칙\n\n{}\n", rd::CONTRACT));
        write(&unit, "docs/architecture.md", arch());
        write(&unit, "docs/decisions/2026-11-06-제목.md", DECISION);
        Unit { tmp, unit }
    }

    fn write(&self, rel: &str, body: impl AsRef<[u8]>) -> PathBuf {
        write(&self.unit, rel, body)
    }

    fn rm(&self, rel: &str) {
        std::fs::remove_file(self.unit.join(rel)).unwrap();
    }

    fn problems(&self) -> Vec<String> {
        rd::check(&Disk::new(&self.unit), false)
    }

    fn any(&self, word: &str) -> bool {
        self.problems().iter().any(|p| p.contains(word))
    }
}

#[test]
fn test_clean_unit_passes() {
    assert_eq!(Unit::new().problems(), Vec::<String>::new());
}

#[test]
fn test_no_agents_fails() {
    let u = Unit::new();
    u.rm("AGENTS.md");
    assert_eq!(u.problems(), ["AGENTS.md 가 없다"]);
}

#[test]
fn test_old_contract_fails() {
    let u = Unit::new();
    u.write("AGENTS.md", rd::CONTRACT.replace("비밀값은", "비밀 값은"));
    assert!(u.any("계약 블록"));
}

#[test]
fn test_block_without_blank_lines_still_passes() {
    let u = Unit::new();
    u.write("AGENTS.md", rd::CONTRACT.replace("\n\n", "\n"));
    assert!(u.problems().is_empty());
}

#[test]
fn test_public_block_without_blank_lines_still_passes() {
    let u = Unit::new();
    u.write("AGENTS.md", rd::CONTRACT_PUBLIC.replace("\n\n", "\n"));
    assert!(u.problems().is_empty());
}

#[test]
fn test_blocks_have_blank_lines_around_comments() {
    for block in [rd::CONTRACT, rd::CONTRACT_PUBLIC] {
        let lines: Vec<&str> = block.split('\n').collect();
        assert_eq!((lines[1], lines[lines.len() - 2]), ("", ""));
    }
}

#[test]
fn test_public_block_skips_doc_rules() {
    let u = Unit::new();
    u.write("AGENTS.md", rd::CONTRACT_PUBLIC);
    u.rm("docs/architecture.md");
    assert!(u.problems().is_empty());
}

#[test]
fn test_public_block_says_write_docs_but_do_not_commit() {
    assert!(rd::CONTRACT_PUBLIC.contains("`docs/`에 쓰고"));
    assert!(rd::CONTRACT_PUBLIC.contains("커밋하지 않는다"));
    assert!(!rd::CONTRACT_PUBLIC.contains("쓰지 말고"));
}

#[test]
fn test_old_public_block_is_not_current_and_gets_replaced() {
    let old = "<!-- repo-docs:contract-public v1 -->\n\n## 문서\n\n이 저장소에는 개발 문서를 커밋하지 않는다. `docs/`에 새 문서를 쓰지 말고, 작업을 맡긴 사람에게 어디에 남길지 묻는다.\n\n<!-- /repo-docs:contract-public -->";
    let u = Unit::new();
    u.write("AGENTS.md", old);
    assert_eq!(u.problems(), ["계약 블록이 없거나 현재 판이 아니다"]);
    assert_eq!(rd::put_block(&format!("앞\n\n{old}\n"), rd::CONTRACT_PUBLIC), format!("앞\n\n{}\n", rd::CONTRACT_PUBLIC));
}

#[test]
fn test_this_repo_agents_has_current_block() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    assert!(rd::check(&Disk::new(&root), true).is_empty());
}

#[test]
fn test_contract_only() {
    let u = Unit::new();
    u.rm("docs/architecture.md");
    assert!(rd::check(&Disk::new(&u.unit), true).is_empty());
    assert!(u.any("architecture.md 가 없다"));
}

#[test]
fn test_long_architecture_fails() {
    let u = Unit::new();
    u.write("docs/architecture.md", arch() + &"줄\n".repeat(151));
    assert!(u.any("150"));
}

#[test]
fn test_missing_section_fails() {
    let u = Unit::new();
    u.write("docs/architecture.md", arch().replace("## 배포", "## 다른 절"));
    assert_eq!(u.problems(), ["docs/architecture.md 에 '배포' 절이 없다"]);
}

#[test]
fn test_missing_path_fails() {
    let u = Unit::new();
    u.write("docs/architecture.md", arch() + "`src/없는파일.py`\n");
    assert_eq!(u.problems(), ["docs/architecture.md 의 경로가 없다: src/없는파일.py"]);
}

#[test]
fn test_real_path_with_line_passes() {
    let u = Unit::new();
    u.write("src/a.py", "");
    u.write("docs/architecture.md", arch() + "`src/a.py:12`\n");
    assert!(u.problems().is_empty());
}

#[test]
fn test_path_with_line_range_passes() {
    let u = Unit::new();
    u.write("src/a.py", "");
    u.write("docs/architecture.md", arch() + "`src/a.py:12-30`\n");
    assert!(u.problems().is_empty());
}

#[test]
fn test_broken_utf8_is_a_problem_not_a_crash() {
    let cp949 = [0xC7u8, 0xD1, 0xB1, 0xDB]; // "한글"
    for rel in ["AGENTS.md", "docs/architecture.md", "docs/decisions/2026-11-06-깨짐.md", "CLAUDE.md"] {
        let u = Unit::new();
        u.write(rel, cp949);
        assert!(u.any("UTF-8"), "{rel}: {:?}", u.problems());
    }
}

#[test]
fn test_folder_named_like_a_decision_is_skipped() {
    let u = Unit::new();
    std::fs::create_dir(u.unit.join("docs/decisions/2026-11-06-폴더.md")).unwrap();
    assert!(u.problems().is_empty());
}

#[test]
fn test_more_token_shapes() {
    let a1 = "a1".repeat(15);
    for value in [format!("sk-ant-api03-{a1}"), format!("sk-proj-{a1}"), format!("github_pat_{a1}"), format!("ghs_{a1}")] {
        let u = Unit::new();
        u.write("docs/decisions/2026-11-06-값.md", format!("{DECISION}{value}"));
        assert!(!u.problems().is_empty(), "{}", &value[..8]);
    }
}

#[test]
fn test_more_secret_shapes() {
    let cases = [
        ("AWS 키", "AKIA".to_owned() + &"A".repeat(16)),
        ("Slack 토큰", "xoxb-".to_owned() + &"1".repeat(10)),
        ("개인 키", "-----BEGIN RSA PRIVATE KEY".to_owned()),
        ("JWT", format!("eyJ{}.eyJ", "a".repeat(20))),
        ("Google 키", "AIza".to_owned() + &"a".repeat(30)),
        ("API 키", "sk-".to_owned() + &"a".repeat(20)),
    ];
    for (name, value) in cases {
        let u = Unit::new();
        u.write("docs/x.md", format!("앞 {value} 뒤"));
        assert_eq!(u.problems(), [format!("docs/x.md: {name} 모양이 있다")]);
    }
}

#[test]
fn test_words_ending_in_sk_are_not_keys() {
    let u = Unit::new();
    u.write("docs/decisions/2026-11-06-값.md", format!("{DECISION}task-{}", "a".repeat(30)));
    assert!(u.problems().is_empty());
}

#[test]
fn test_key_after_a_non_letter_byte_is_found() {
    let u = Unit::new();
    let mut body = vec![0xFFu8];
    body.extend(format!("sk-{}", "a".repeat(20)).as_bytes());
    u.write("docs/x.bin", body);
    assert_eq!(u.problems(), ["docs/x.bin: API 키 모양이 있다"]);
}

#[test]
fn test_non_paths_pass() {
    let marks = [
        "git status",
        "https://x.test/a/b",
        "$HOME/x",
        "a/b/*.py",
        "<경로>/x",
        "env.VAR",
        "/api/items",
        "~/a/b",
        "@supabase/supabase-js",
        "src/lib/{domain}/queries.ts",
        "app/(protected)/x.ts",
        "localhost:3000/dev",
        "ghcr.io/x/img:latest",
        "file:../other-engine",
    ];
    let u = Unit::new();
    u.write("docs/architecture.md", arch() + &marks.map(|m| format!("`{m}`")).join(" ") + "\n");
    assert!(u.problems().is_empty());
}

#[test]
fn test_path_from_repo_top_passes() {
    let u = Unit::new();
    let top = u.tmp.join("top");
    let sub = top.join("module");
    std::fs::create_dir_all(&sub).unwrap();
    git(&top, &["init", "-q"]);
    write(&top, "shared/x.py", "");
    write(&sub, "AGENTS.md", rd::CONTRACT);
    write(&sub, "docs/architecture.md", arch() + "`shared/x.py`\n");
    assert!(rd::check(&Disk::new(&sub), false).is_empty());
}

#[test]
fn test_bad_decision_name_fails() {
    let u = Unit::new();
    u.write("docs/decisions/결정.md", DECISION);
    assert_eq!(u.problems(), ["결정 파일 이름이 서식과 다르다: 결정.md"]);
}

#[test]
fn test_bad_decision_head_fails() {
    let u = Unit::new();
    u.write("docs/decisions/2026-11-06-나쁨.md", DECISION.replace("종류: 결정", "종류: 메모"));
    u.write("docs/decisions/2026-11-06-빠짐.md", "# 제목\n");
    assert_eq!(
        u.problems(),
        ["결정 파일 머리말이 서식과 다르다: 2026-11-06-나쁨.md", "결정 파일 머리말이 서식과 다르다: 2026-11-06-빠짐.md"]
    );
}

#[test]
fn test_decision_head_reads_crlf() {
    let u = Unit::new();
    u.write("docs/decisions/2026-11-06-윈도.md", DECISION.replace('\n', "\r\n"));
    assert!(u.problems().is_empty());
}

#[test]
fn test_vault_words_fail() {
    let u = Unit::new();
    u.write("CLAUDE.md", "# 규칙\n\n볼트에 쓴다\n");
    assert_eq!(u.problems(), ["CLAUDE.md: 볼트를 가리키는 문장이 있다"]);
}

#[test]
fn test_vault_word_in_block_passes() {
    assert!(rd::CONTRACT.contains("볼트"));
    let u = Unit::new();
    u.write("CLAUDE.md", rd::CONTRACT);
    assert!(u.problems().is_empty());
}

#[test]
fn test_same_file_behind_two_names_is_read_once() {
    let u = Unit::new();
    u.write("CLAUDE.md", format!("볼트\n\n{}\n", rd::CONTRACT));
    u.rm("AGENTS.md");
    link(&u.unit, "AGENTS.md", "CLAUDE.md");
    assert_eq!(u.problems(), ["CLAUDE.md: 볼트를 가리키는 문장이 있다"]);
}

#[test]
fn test_changelog_in_docs_fails() {
    let u = Unit::new();
    u.write("docs/history/Changelog.md", "옛\n");
    assert!(u.problems().is_empty());
    u.write("docs/CHANGELOG.md", "새\n");
    assert_eq!(u.problems(), ["변경 이력은 쓰지 않는다: docs/CHANGELOG.md"]);
}

#[test]
fn test_secret_in_docs_fails() {
    let u = Unit::new();
    let value = "ghp_".to_owned() + &"a1".repeat(12);
    u.write("docs/decisions/2026-11-06-값.md", format!("{DECISION}{value}"));
    let found = u.problems();
    assert!(!found.is_empty());
    assert!(!found.join("\n").contains(&value));
}

#[test]
fn test_secret_in_history_passes() {
    let u = Unit::new();
    let value = "ghp_".to_owned() + &"a1".repeat(12);
    u.write("docs/history/x.md", &value);
    u.write("docs/superpowers/x.md", &value);
    assert!(u.problems().is_empty());
}

// ---------- PutBlock ----------

#[test]
fn test_put_block_appends() {
    assert_eq!(rd::put_block("# 규칙\n", rd::CONTRACT), format!("# 규칙\n\n{}\n", rd::CONTRACT));
    assert_eq!(rd::put_block(" \n", rd::CONTRACT), format!("{}\n", rd::CONTRACT));
}

#[test]
fn test_put_block_replaces_old_version() {
    let old = "<!-- repo-docs:contract v0 -->\n옛 글\n<!-- /repo-docs:contract -->";
    assert_eq!(rd::put_block(&format!("앞\n\n{old}\n\n뒤\n"), rd::CONTRACT), format!("앞\n\n{}\n\n뒤\n", rd::CONTRACT));
}

#[test]
fn test_put_block_same_is_noop() {
    let once = rd::put_block("# 규칙\n", rd::CONTRACT);
    assert_eq!(rd::put_block(&once, rd::CONTRACT), once);
}

#[test]
fn test_put_block_does_not_mix_public_and_private_ends() {
    let mixed = "<!-- repo-docs:contract v1 -->\n가\n<!-- /repo-docs:contract-public -->\n";
    assert_eq!(rd::put_block(mixed, rd::CONTRACT), format!("{}\n\n{}\n", mixed.trim_end(), rd::CONTRACT));
}

// ---------- Contract, List ----------

struct Dev {
    tmp: Tmp,
    dev: PathBuf,
}

const TRAILER: &str = "Co-Authored-By: 시험 <noreply@example.test>";

impl Dev {
    fn new() -> Dev {
        let tmp = Tmp::new("repodocs-dev");
        let dev = tmp.join("Dev");
        std::fs::create_dir(&dev).unwrap();
        Dev { tmp, dev }
    }

    fn repo_with(&self, name: &str, files: &[(&str, &str)], links: &[(&str, &str)], base: &str) -> PathBuf {
        let bare = self.tmp.join("remote").join(format!("{}.git", name.replace('/', "-")));
        std::fs::create_dir_all(&bare).unwrap();
        git(&bare, &["init", "-q", "--bare", "-b", base]);
        let top = self.dev.join(name);
        std::fs::create_dir_all(&top).unwrap();
        git(&top, &["init", "-q", "-b", base]);
        git(&top, &["remote", "add", "origin", bare.to_str().unwrap()]);
        for (rel, text) in files {
            write(&top, rel, text);
        }
        for (rel, target) in links {
            link(&top, rel, target);
        }
        git(&top, &["add", "-A"]);
        git(&top, &["commit", "-q", "-m", "처음"]);
        git(&top, &["push", "-q", "origin", base]);
        top
    }

    fn repo(&self) -> PathBuf {
        self.repo_with("r", &[("CLAUDE.md", "# 규칙\n")], &[("AGENTS.md", "CLAUDE.md")], "main")
    }

    fn table(&self, repos: &str) -> PathBuf {
        write(self.tmp.path(), "table.json", format!(r#"{{"repos": {repos}}}"#))
    }

    fn cli(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_engram-cli"))
            .arg("repo-docs")
            .args(args)
            .envs(ENV)
            .env_remove("ENGRAM_CONFIG")
            .env("HOME", self.tmp.path())
            .output()
            .unwrap()
    }

    /// 표에 `r` 하나를 `cfg` 로 두고 계약을 넣는다. 종료 코드, 표준 출력, 표준 오류.
    fn contract(&self, cfg: &str, extra: &[&str]) -> (i32, String, String) {
        let table = self.table(&format!(r#"{{"r": {cfg}}}"#));
        let dev = self.dev.to_str().unwrap();
        let mut args = vec!["contract", "r", "--dev", dev, "--table", table.to_str().unwrap()];
        args.extend(extra);
        let out = self.cli(&args);
        let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_owned();
        (out.status.code().unwrap(), text(&out.stdout), text(&out.stderr))
    }

    fn tree(&self) -> PathBuf {
        self.dev.join("_worktrees/r-docs")
    }
}

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn test_contract_writes_real_file_behind_symlink() {
    let d = Dev::new();
    d.repo();
    assert_eq!(d.contract("{}", &[]).1, "changed");
    let wt = d.tree();
    assert!(wt.join("AGENTS.md").symlink_metadata().unwrap().file_type().is_symlink());
    assert!(read(wt.join("CLAUDE.md")).contains(rd::CONTRACT));
    assert!(rd::check(&Disk::new(&wt), true).is_empty());
}

#[test]
fn test_contract_writes_agents_file() {
    let d = Dev::new();
    d.repo_with("r", &[("AGENTS.md", "# 봇\n"), ("CLAUDE.md", "# 사람\n")], &[], "main");
    d.contract("{}", &[]);
    assert!(read(d.tree().join("AGENTS.md")).contains(rd::CONTRACT));
    assert_eq!(read(d.tree().join("CLAUDE.md")), "# 사람\n");
}

#[test]
fn test_contract_creates_agents_when_none() {
    let d = Dev::new();
    d.repo_with("r", &[("README.md", "# 설명\n")], &[], "main");
    d.contract(r#"{"public": true}"#, &[]);
    assert!(read(d.tree().join("AGENTS.md")).contains(rd::CONTRACT_PUBLIC));
}

#[test]
fn test_contract_all_units() {
    let d = Dev::new();
    d.repo_with(
        "r",
        &[("CLAUDE.md", "# 맨 위\n"), ("m/CLAUDE.md", "# 모듈\n")],
        &[("AGENTS.md", "CLAUDE.md"), ("m/AGENTS.md", "CLAUDE.md")],
        "main",
    );
    d.contract(r#"{"units": [".", "m"]}"#, &[]);
    let wt = d.tree();
    assert_eq!(git(&wt, &["rev-list", "--count", "origin/main..HEAD"]).trim(), "1");
    assert!(rd::check(&Disk::new(&wt.join("m")), true).is_empty());
    assert!(rd::check(&Disk::new(&wt), true).is_empty());
}

#[test]
fn test_contract_public_block() {
    let d = Dev::new();
    d.repo();
    d.contract(r#"{"public": true}"#, &[]);
    let text = read(d.tree().join("CLAUDE.md"));
    assert!(text.contains(rd::CONTRACT_PUBLIC));
    assert!(!text.contains(rd::CONTRACT));
}

#[test]
fn test_contract_uses_base_not_head() {
    let d = Dev::new();
    let top = d.repo();
    git(&top, &["checkout", "-q", "-b", "other"]);
    write(&top, "OTHER.md", "다른 브랜치\n");
    git(&top, &["add", "-A"]);
    git(&top, &["commit", "-q", "-m", "다른"]);
    d.contract(r#"{"base": "main"}"#, &[]);
    assert!(!d.tree().join("OTHER.md").exists());
}

#[test]
fn test_contract_leaves_checkout_alone() {
    let d = Dev::new();
    let top = d.repo();
    write(&top, "CLAUDE.md", "# 커밋 안 한 변경\n");
    let head = git(&top, &["rev-parse", "HEAD"]);
    d.contract("{}", &[]);
    assert_eq!(read(top.join("CLAUDE.md")), "# 커밋 안 한 변경\n");
    assert_eq!(git(&top, &["rev-parse", "HEAD"]), head);
}

#[test]
fn test_contract_stops_when_worktree_exists() {
    let d = Dev::new();
    d.repo();
    std::fs::create_dir_all(d.tree()).unwrap();
    let (code, _, err) = d.contract("{}", &[]);
    assert_eq!(code, 2);
    assert!(err.starts_with("멈춤: 이미 있다"), "{err}");
}

#[test]
fn test_contract_same_makes_no_commit() {
    let d = Dev::new();
    let full = format!("# 규칙\n\n{}\n", rd::CONTRACT);
    let top = d.repo_with("r", &[("CLAUDE.md", &full)], &[("AGENTS.md", "CLAUDE.md")], "main");
    assert_eq!(d.contract("{}", &[]), (0, "same".to_owned(), String::new()));
    assert!(!d.tree().exists());
    assert!(!git(&top, &["branch", "--list"]).contains(rd::BRANCH));
}

#[test]
fn test_failed_commit_leaves_nothing_behind() {
    let d = Dev::new();
    let top = d.repo();
    let hooks = d.tmp.join("hooks");
    let hook = write(&hooks, "pre-commit", "#!/bin/sh\necho 막음\nexit 1\n");
    std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    git(&top, &["config", "core.hooksPath", hooks.to_str().unwrap()]);
    let (code, _, err) = d.contract("{}", &[]);
    assert_eq!(code, 2);
    assert!(err.contains("막음"), "{err}");
    assert!(!d.tree().exists());
    assert!(!git(&top, &["branch", "--list"]).contains(rd::BRANCH));
    git(&top, &["config", "--unset", "core.hooksPath"]);
    assert_eq!(d.contract("{}", &[]).1, "changed");
}

#[test]
fn test_missing_unit_stops_and_cleans_up() {
    let d = Dev::new();
    let top = d.repo();
    let (code, _, err) = d.contract(r#"{"units": [".", "없는모듈"]}"#, &[]);
    assert_eq!(code, 2);
    assert!(err.contains("없는모듈"), "{err}");
    assert!(!d.tree().exists());
    assert!(!git(&top, &["branch", "--list"]).contains(rd::BRANCH));
}

#[test]
fn test_contract_branch_can_be_named() {
    let d = Dev::new();
    let top = d.repo();
    d.contract("{}", &["--branch", "claude/other-name"]);
    assert!(git(&top, &["branch", "--list"]).contains("claude/other-name"));
}

#[test]
fn test_contract_trailer() {
    let d = Dev::new();
    d.repo();
    d.contract("{}", &["--trailer", TRAILER]);
    assert!(git(&d.tree(), &["log", "-1", "--format=%B"]).contains(TRAILER));
}

#[test]
fn test_contract_unknown_repo_stops() {
    let d = Dev::new();
    let table = d.table("{}");
    let out = d.cli(&["contract", "표에없음", "--dev", d.dev.to_str().unwrap(), "--table", table.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("표에없음"));
}

#[test]
fn test_contract_keeps_crlf() {
    let d = Dev::new();
    d.repo_with("r", &[("CLAUDE.md", "# 규칙\r\n\r\n본문\r\n")], &[("AGENTS.md", "CLAUDE.md")], "main");
    assert_eq!(d.contract("{}", &[]).1, "changed");
    let data = std::fs::read(d.tree().join("CLAUDE.md")).unwrap();
    let text = String::from_utf8(data).unwrap();
    assert!(text.contains("본문") && text.contains("repo-docs:contract"));
    assert!(!text.replace("\r\n", "").contains('\n'), "LF 줄이 섞였다");
}

#[test]
fn test_list_prints_every_unit() {
    let d = Dev::new();
    let full = format!("# 규칙\n\n{}\n", rd::CONTRACT);
    let top = d.repo_with(
        "r",
        &[("CLAUDE.md", &full), ("m/CLAUDE.md", "# 모듈\n"), ("docs/architecture.md", &arch())],
        &[("AGENTS.md", "CLAUDE.md")],
        "main",
    );
    git(&top, &["fetch", "-q", "origin"]);
    let table = json::loads(r#"{"repos": {"r": {"units": [".", "m"]}, "없는곳": {}}}"#).unwrap();
    let rows = rd::listing(&d.dev, &table).unwrap();
    let row = |n: &str, c: bool, a: bool, w: &str| (n.to_owned(), c, a, w.to_owned());
    assert_eq!(rows, [row("r", true, true, ""), row("r/m", false, false, ""), row("없는곳", false, false, "저장소 없음")]);
    let out = d.cli(&["list", "--dev", d.dev.to_str().unwrap(), "--table", d.table(r#"{"r": {"units": [".", "m"]}}"#).to_str().unwrap()]);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "r\t계약 있음\t구조 있음\nr/m\t계약 없음\t구조 없음\n");
}

#[test]
fn test_list_tells_unfetched_from_missing() {
    let d = Dev::new();
    d.repo();
    let table = json::loads(r#"{"repos": {"r": {"base": "없는브랜치"}}}"#).unwrap();
    let rows = rd::listing(&d.dev, &table).unwrap();
    assert_eq!(rows, [("r".to_owned(), false, false, "원격 브랜치 origin/없는브랜치 를 받지 않음".to_owned())]);
}

#[test]
fn test_tracked_symlink_loop_is_none() {
    let d = Dev::new();
    let top = d.repo_with("r", &[("CLAUDE.md", "# 규칙\n")], &[("AGENTS.md", "B.md"), ("B.md", "AGENTS.md")], "main");
    let g = Git::new(&top, "HEAD", "").unwrap();
    assert!(!g.is_file("AGENTS.md"));
    assert_eq!(g.bytes("AGENTS.md"), None);
    assert_eq!(rd::check(&g, false), ["AGENTS.md 가 없다"]);
}

// ---------- Git 기록에서 검사(개발 화면) ----------

/// 저장소 하나를 커밋하고 같은 자리를 폴더와 git 기록에서 검사한다.
fn both(files: &[(&str, &str)], links: &[(&str, &str)], unit: &str) -> (Vec<String>, Vec<String>) {
    let d = Dev::new();
    let top = d.repo_with("r", files, links, "main");
    let disk = rd::check(&Disk::new(&top.join(unit)), false);
    let prefix = if unit.is_empty() { String::new() } else { format!("{unit}/") };
    let tree = rd::check(&Git::new(&top, "HEAD", &prefix).unwrap(), false);
    (disk, tree)
}

#[test]
fn test_git_view_matches_folder_when_clean() {
    let (full, a) = (format!("# 규칙\n\n{}\n", rd::CONTRACT), arch() + "`src/a.py:3` `docs/decisions`\n");
    let files =
        [("CLAUDE.md", full.as_str()), ("docs/architecture.md", &a), ("src/a.py", ""), ("docs/decisions/2026-11-06-제목.md", DECISION)];
    let (disk, tree) = both(&files, &[("AGENTS.md", "CLAUDE.md")], "");
    assert!(disk.is_empty(), "{disk:?}");
    assert_eq!(tree, disk);
}

#[test]
fn test_git_view_matches_folder_on_every_problem() {
    let full = format!("볼트\n\n{}\n", rd::CONTRACT);
    let a = arch().replace("## 배포", "## 딴") + &"줄\n".repeat(151) + "`src/없음.py` `m/docs`\n";
    let secret = format!("{DECISION}ghp_{}", "a1".repeat(12));
    let files = [
        ("m/AGENTS.md", full.as_str()),
        ("m/docs/architecture.md", &a),
        ("m/docs/decisions/결정.md", DECISION),
        ("m/docs/decisions/2026-11-06-빠짐.md", "# 제목\n"),
        ("m/docs/decisions/2026-11-06-값.md", &secret),
        ("m/docs/CHANGELOG.md", "새\n"),
        ("m/docs/history/CHANGELOG.md", "옛\n"),
    ];
    let (disk, tree) = both(&files, &[("m/CLAUDE.md", "AGENTS.md"), ("m/docs/link.md", "CHANGELOG.md")], "m");
    let want = [
        "CLAUDE.md: 볼트를 가리키는 문장이 있다",
        "docs/architecture.md 가 150줄을 넘는다",
        "docs/architecture.md 에 '배포' 절이 없다",
        "docs/architecture.md 의 경로가 없다: src/없음.py",
        "결정 파일 머리말이 서식과 다르다: 2026-11-06-빠짐.md",
        "결정 파일 이름이 서식과 다르다: 결정.md",
        "변경 이력은 쓰지 않는다: docs/CHANGELOG.md",
        "docs/decisions/2026-11-06-값.md: GitHub 토큰 모양이 있다",
    ];
    assert_eq!(disk, want);
    assert_eq!(tree, disk);
}

#[test]
fn test_git_view_paths_from_top_and_parent() {
    let full = format!("{}\n", rd::CONTRACT);
    let a = arch() + "`shared/x.py` `../shared/x.py` `src/../src/y.py`\n";
    let files = [("m/AGENTS.md", full.as_str()), ("m/docs/architecture.md", &a), ("shared/x.py", ""), ("m/src/y.py", "")];
    let (disk, tree) = both(&files, &[], "m");
    assert!(disk.is_empty(), "{disk:?}");
    assert_eq!(tree, disk);
}

#[test]
fn test_git_view_reads_commits_not_the_folder() {
    let d = Dev::new();
    let full = format!("{}\n", rd::CONTRACT);
    let top = d.repo_with("r", &[("AGENTS.md", &full), ("docs/architecture.md", &arch())], &[], "main");
    std::fs::remove_file(top.join("docs/architecture.md")).unwrap();
    assert_eq!(rd::check(&Disk::new(&top), false), ["docs/architecture.md 가 없다"]);
    assert!(rd::check(&Git::new(&top, "HEAD", "").unwrap(), false).is_empty());
}

#[test]
fn test_git_view_of_unknown_revision_is_none() {
    let d = Dev::new();
    let top = d.repo();
    assert!(Git::new(&top, "origin/없음", "").is_none());
}

// ---------- 명령 ----------

#[test]
fn test_check_command_exit_codes() {
    let d = Dev::new();
    let u = Unit::new();
    let out = d.cli(&["check", u.unit.to_str().unwrap()]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned()), (Some(0), "통과\n".to_owned()));
    u.rm("docs/architecture.md");
    let out = d.cli(&["check", u.unit.to_str().unwrap()]);
    assert_eq!(
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned()),
        (Some(1), "docs/architecture.md 가 없다\n".to_owned())
    );
    let out = d.cli(&["check", u.unit.to_str().unwrap(), "--contract"]);
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn test_check_command_defaults_to_this_folder() {
    let u = Unit::new();
    let out = Command::new(env!("CARGO_BIN_EXE_engram-cli")).args(["repo-docs", "check"]).current_dir(&u.unit).envs(ENV).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
}

#[test]
fn test_guide_command_prints_guide() {
    let out = Dev::new().cli(&["guide"]);
    assert_eq!(String::from_utf8(out.stdout).unwrap(), format!("{}\n", rd::GUIDE));
}

#[test]
fn test_bad_usage_exits_two() {
    let d = Dev::new();
    for args in [
        &[][..],
        &["없는명령"],
        &["check", "a", "b"],
        &["check", "--없음"],
        &["contract"],
        &["list", "x"],
        &["guide", "x"],
        &["contract", "r", "--dev"],
    ] {
        let out = d.cli(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("usage: engram-cli repo-docs"), "{args:?}");
    }
    let out = d.cli(&["--help"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("check"));
}

#[test]
fn test_missing_table_stops() {
    let d = Dev::new();
    let out = d.cli(&["list", "--dev", d.dev.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("멈춤: 표를 읽지 못했다"));
}

// ---------- Guide ----------

#[test]
fn test_guide_names_each_step() {
    for word in ["architecture.md", "decisions", "work plan", "불분명", "repo-docs check", "work claim", "runbooks", "prettier"] {
        assert!(rd::GUIDE.contains(word), "{word}");
    }
}

#[test]
fn test_guide_has_no_tool_specific_step() {
    for word in ["Claude Code", "Cursor", "Codex"] {
        assert!(!rd::GUIDE.contains(word), "{word}");
    }
}
