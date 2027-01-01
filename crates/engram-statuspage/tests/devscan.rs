//! 저장소 읽기(devscan). 임시 git 저장소를 실제로 만든다. DB 와 API 는 쓰지 않는다.
//!
//! 실행 파일 안쪽을 바꿀 수 없어 `PATH` 맨 앞에 둔 가짜 git 으로 git 의 답을 바꾼다.
//! 5분 저장의 시계는 시험 시계 파일(`ENGRAM_TEST_CLOCK`)이다.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{Calls, executable};
use engram_testkit::time::Dt;
use engram_testkit::{Tmp, Value, json, unique};

const TODAY: &str = "2026-11-06";
const NOON: &str = "2026-11-06T12:00:00+09:00";

fn git(repo: &str, args: &[&str], when: &str) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .envs([("GIT_AUTHOR_DATE", when), ("GIT_COMMITTER_DATE", when), ("GIT_AUTHOR_NAME", "t"), ("GIT_AUTHOR_EMAIL", "t@example.test")])
        .envs([("GIT_COMMITTER_NAME", "t"), ("GIT_COMMITTER_EMAIL", "t@example.test"), ("GIT_CONFIG_GLOBAL", "/dev/null")])
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn commit(repo: &str, name: &str, when: &str, under: &str) {
    let path = Path::new(repo).join(under).join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, name).unwrap();
    git(repo, &["add", "."], when);
    git(repo, &["commit", "-m", &format!("{name} 커밋")], when);
}

/// `shutil.which("git")`.
fn which_git() -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|d| d.join("git")).find(|p| p.is_file()).unwrap()
}

/// 실행 파일 쪽의 `mock.patch(subprocess.run)` 자리. PATH 맨 앞의 git 이 불린 줄을 적는다.
struct GitLog(PathBuf);

impl GitLog {
    fn call_count(&self) -> usize {
        std::fs::read_to_string(&self.0).map_or(0, |t| t.lines().count())
    }

    fn assert_not_called(&self) {
        assert_eq!(self.call_count(), 0, "{}", std::fs::read_to_string(&self.0).unwrap_or_default());
    }
}

/// 시험마다 새 폴더, 새 저장소, 새 `--calls` 자식이다.
struct Base {
    root: Tmp,
    repo: String,
    calls: Calls,
}

impl Base {
    fn new() -> Base {
        let root = Tmp::new("devscan");
        let repo = make(&root, "repo");
        let mut calls = Calls::new();
        calls.ok("devscan.clear_cache", json!([]));
        Base { root, repo, calls }
    }

    /// PATH 맨 앞에 가짜 git 을 두고 `--calls` 자식을 새로 띄운다. script 가 없으면 진짜 git 으로 넘긴다.
    fn use_git(&mut self, script: Option<&str>) -> GitLog {
        let folder = self.root.join(format!("git-{}", unique()));
        std::fs::create_dir(&folder).unwrap();
        let fake = folder.join("git");
        let act = script.map_or_else(|| format!("exec {} \"$@\"", which_git().display()), str::to_owned);
        std::fs::write(&fake, format!("#!/bin/sh\necho \"$*\" >> \"{}/calls\"\n{act}\n", folder.display())).unwrap();
        executable(&fake);
        let path = format!("{}:{}", folder.display(), std::env::var("PATH").unwrap());
        self.calls = Calls::with_env(&[("PATH", &path)]);
        GitLog(folder.join("calls"))
    }

    fn scan(&mut self, path: Option<&str>, today: &str) -> Value {
        self.calls.ok("devscan.scan", json!([path, today]))
    }

    fn scan_all(&mut self, paths: &[Option<&str>], today: &str) -> Value {
        self.calls.ok("devscan.scan_all", json!([paths, today]))
    }

    /// 줄의 「지나온 길」 글 칸. 검사 결과의 `roadmap` 칸이고, git 에서 읽는다.
    fn past(&mut self, path: &str) -> Value {
        self.scan(Some(path), TODAY)["roadmap"].clone()
    }

    /// `statusbin.clock(datetime.fromtimestamp(seconds, timezone.utc))`. Rust 의 5분 저장은 시험 시계를 따른다.
    fn monotonic(&self, seconds: i64) {
        self.calls.clock(Some(&Dt(seconds).fmt("%Y-%m-%dT%H:%M:%S+00:00")));
    }
}

fn make(root: &Tmp, name: &str) -> String {
    let path = root.join(name);
    std::fs::create_dir(&path).unwrap();
    let path = path.to_string_lossy().into_owned();
    git(&path, &["init", "-q", "-b", "main"], NOON);
    path
}

fn pick(s: &Value, keys: &[&str]) -> Value {
    Value::Array(keys.iter().map(|k| s[*k].clone()).collect())
}

// ---------- Commits ----------

#[test]
fn test_recent_starts_at_midnight_yesterday_in_korea() {
    let mut b = Base::new();
    commit(&b.repo, "a", "2026-11-04T23:59:59+09:00", "");
    commit(&b.repo, "b", "2026-11-05T00:00:00+09:00", "");
    commit(&b.repo, "c", "2026-11-05T15:30:00+00:00", ""); // 한국으로는 11월 6일
    let repo = b.repo.clone();
    let s = b.scan(Some(&repo), TODAY);
    assert_eq!(pick(&s, &["state", "total", "recent", "first", "last"]), json!(["ok", 3, 2, "2026-11-04", "2026-11-06"]));
}

#[test]
fn test_merge_commits_are_not_counted() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "a", NOON, "");
    git(&repo, &["checkout", "-q", "-b", "side"], NOON);
    commit(&repo, "b", NOON, "");
    git(&repo, &["checkout", "-q", "main"], NOON);
    commit(&repo, "c", NOON, "");
    git(&repo, &["merge", "-q", "--no-ff", "-m", "합침", "side"], NOON);
    assert_eq!(b.scan(Some(&repo), TODAY)["total"], json!(3));
}

#[test]
fn test_other_branches_are_counted() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "a", NOON, "");
    git(&repo, &["checkout", "-q", "-b", "side"], NOON);
    commit(&repo, "b", NOON, "");
    git(&repo, &["checkout", "-q", "main"], NOON);
    assert_eq!(b.scan(Some(&repo), TODAY)["recent"], json!(2));
}

#[test]
fn test_subfolder_counts_only_below_it() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "a", NOON, "");
    commit(&repo, "b", NOON, "sub");
    let s = b.scan(Some(&format!("{repo}/sub")), TODAY);
    assert_eq!(pick(&s, &["total", "whole", "top"]), json!([1, false, repo]));
    assert_eq!(b.scan(Some(&repo), TODAY)["whole"], json!(true));
}

#[test]
fn test_same_key_for_repo_and_subfolder() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "b", NOON, "sub");
    assert_eq!(b.scan(Some(&format!("{repo}/sub")), TODAY)["key"], b.scan(Some(&repo), TODAY)["key"]);
}

#[test]
fn test_empty_repo_is_ok() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    let s = b.scan(Some(&repo), TODAY);
    assert_eq!(pick(&s, &["state", "total", "first", "last", "subject"]), json!(["ok", 0, null, null, null]));
}

#[test]
fn test_plain_folder_failed() {
    let mut b = Base::new();
    std::fs::create_dir(b.root.join("plain")).unwrap();
    let plain = b.root.join("plain").to_string_lossy().into_owned();
    assert_eq!(b.scan(Some(&plain), TODAY)["state"], json!("failed"));
}

#[test]
fn test_gone_paths_never_call_git() {
    let mut b = Base::new();
    let run = b.use_git(None);
    let gone = b.root.join("없음").to_string_lossy().into_owned();
    for path in [Some(gone.as_str()), Some("relative/path"), Some(""), None] {
        assert_eq!(b.scan(path, TODAY)["state"], json!("gone"), "{path:?}");
    }
    run.assert_not_called();
}

#[test]
fn test_timeout_is_failed() {
    let mut b = Base::new();
    b.use_git(Some("exec sleep 11"));
    let repo = b.repo.clone();
    assert_eq!(b.scan(Some(&repo), TODAY)["state"], json!("failed"));
}

#[test]
fn test_remote_becomes_owner_name() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    assert_eq!(b.scan(Some(&repo), TODAY)["repo"], Value::Null);
    git(&repo, &["remote", "add", "origin", "https://github.com/O/N.git"], NOON);
    assert_eq!(b.scan(Some(&repo), TODAY)["repo"], json!("o/n"));
}

#[test]
fn test_stash_is_not_a_commit() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "a", NOON, "");
    std::fs::write(Path::new(&repo).join("a"), "수정함").unwrap();
    std::fs::write(Path::new(&repo).join("new"), "새 파일").unwrap();
    git(&repo, &["stash", "push", "-q", "-u"], NOON);
    let s = b.scan(Some(&repo), TODAY);
    assert_eq!(pick(&s, &["total", "recent", "subject"]), json!([1, 1, "a 커밋"]));
}

#[test]
fn test_broken_commit_time_is_failed() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    let script =
        format!(r#"case "$3" in rev-parse) printf '{repo}\n.git\n';; log) printf '99999999999999999999\000제목\n';; *) exit 1;; esac"#);
    b.use_git(Some(&script));
    assert_eq!(b.scan(Some(&repo), TODAY)["state"], json!("failed"));
}

// ---------- 구조 문서 ----------

#[test]
fn test_docs_behind_counts_commits_after_architecture() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "a", NOON, "");
    commit(&repo, "architecture.md", NOON, "docs");
    commit(&repo, "b", NOON, "");
    commit(&repo, "c", NOON, "src");
    assert_eq!(b.scan(Some(&repo), TODAY)["docs_behind"], json!(2));
}

#[test]
fn test_docs_behind_is_null_without_architecture() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "a", NOON, "");
    assert_eq!(b.scan(Some(&repo), TODAY)["docs_behind"], json!(null));
}

#[test]
fn test_docs_behind_reads_only_below_the_subfolder() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "architecture.md", NOON, "sub/docs");
    commit(&repo, "x", NOON, "sub");
    commit(&repo, "y", NOON, "other");
    assert_eq!(b.scan(Some(&format!("{repo}/sub")), TODAY)["docs_behind"], json!(1));
    assert_eq!(b.scan(Some(&repo), TODAY)["docs_behind"], json!(null));
}

// ---------- 문서 검사(원격 기본 브랜치) ----------

fn put(repo: &str, rel: &str, body: &str) {
    let path = Path::new(repo).join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
    git(repo, &["add", "."], NOON);
    git(repo, &["commit", "-q", "-m", rel], NOON);
}

/// `git clone` 이 해 두는 원격 기본 브랜치 표시. 지금 HEAD 를 받아 온 원격 main 으로 친다.
fn publish(repo: &str) {
    git(repo, &["update-ref", "refs/remotes/origin/main", "HEAD"], NOON);
    git(repo, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"], NOON);
}

fn agents() -> String {
    format!("{}\n", engram_cli::repodocs::CONTRACT)
}

fn arch() -> String {
    ["무엇", "구성", "자료 흐름", "바깥 연결", "배포", "고칠 때 볼 곳"].map(|n| format!("## {n}\n\n글\n")).join("\n")
}

#[test]
fn test_docs_check_reads_the_remote_default_branch() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    put(&repo, "AGENTS.md", &agents());
    publish(&repo);
    let only_here = Path::new(&repo).join("docs/architecture.md");
    std::fs::create_dir_all(only_here.parent().unwrap()).unwrap();
    std::fs::write(&only_here, arch()).unwrap();
    assert_eq!(b.scan(Some(&repo), TODAY)["docs_check"], json!(["docs/architecture.md 가 없다"]), "폴더에만 있는 파일");
    put(&repo, "docs/architecture.md", &arch());
    assert_eq!(b.scan(Some(&repo), TODAY)["docs_check"], json!(["docs/architecture.md 가 없다"]), "받아 오기 전");
    publish(&repo);
    assert_eq!(b.scan(Some(&repo), TODAY)["docs_check"], json!([]));
}

#[test]
fn test_docs_check_is_null_without_remote_or_agents() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    put(&repo, "AGENTS.md", &agents());
    assert_eq!(b.scan(Some(&repo), TODAY)["docs_check"], json!(null), "원격 표시 없음");
    git(&repo, &["rm", "-q", "AGENTS.md"], NOON);
    git(&repo, &["commit", "-q", "-m", "지움"], NOON);
    publish(&repo);
    assert_eq!(b.scan(Some(&repo), TODAY)["docs_check"], json!(null), "AGENTS.md 없음");
}

#[test]
fn test_docs_check_reads_the_subfolder_as_its_own_unit() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    put(&repo, "shared/x.py", "");
    put(&repo, "sub/AGENTS.md", &agents());
    put(&repo, "sub/docs/architecture.md", &(arch() + "`shared/x.py` `src/없음.py`\n"));
    publish(&repo);
    let sub = format!("{repo}/sub");
    assert_eq!(b.scan(Some(&sub), TODAY)["docs_check"], json!(["docs/architecture.md 의 경로가 없다: src/없음.py"]));
    assert_eq!(b.scan(Some(&repo), TODAY)["docs_check"], json!(null));
}

#[test]
fn test_months_are_last_three() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "a", "2026-08-31T12:00:00+09:00", "");
    commit(&repo, "b", "2026-09-01T12:00:00+09:00", "");
    commit(&repo, "c", "2026-11-02T12:00:00+09:00", "");
    assert_eq!(b.scan(Some(&repo), TODAY)["months"], json!([["2026-09", 1], ["2026-10", 0], ["2026-11", 1]]));
}

#[test]
fn test_months_cross_the_year() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "a", "2026-12-01T12:00:00+09:00", "");
    assert_eq!(b.scan(Some(&repo), "2027-01-05")["months"], json!([["2026-11", 0], ["2026-12", 1], ["2027-01", 0]]));
}

#[test]
fn test_newest_subject() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "old", "2026-11-01T12:00:00+09:00", "");
    commit(&repo, "new", "2026-11-02T12:00:00+09:00", "");
    assert_eq!(b.scan(Some(&repo), TODAY)["subject"], json!("new 커밋"));
}

// ---------- 지나온 길 (git 에서 읽는다) ----------

#[test]
fn test_past_takes_newest_three_oldest_first() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    for d in ["2026-11-01", "2026-11-02", "2026-11-03", "2026-11-04"] {
        commit(&repo, d, &format!("{d}T12:00:00+09:00"), "");
    }
    let want: Vec<Value> =
        ["2026-11-02", "2026-11-03", "2026-11-04"].iter().map(|d| json!({"text": format!("{d} 커밋"), "day": d})).collect();
    assert_eq!(b.past(&repo), json!(want));
}

/// 최근 커밋이 하나뿐이어도 칸은 셋을 채운다. 최근 14일로 끊으면 오래 쉰 저장소의 칸이 비어 보인다.
#[test]
fn test_past_fills_three_from_older_history() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    for d in ["2026-08-01", "2026-08-02", "2026-08-03"] {
        commit(&repo, d, &format!("{d}T12:00:00+09:00"), "");
    }
    commit(&repo, "new", NOON, "");
    let want = json!([{"text": "2026-08-02 커밋", "day": "2026-08-02"}, {"text": "2026-08-03 커밋", "day": "2026-08-03"}, {"text": "new 커밋", "day": TODAY}]);
    assert_eq!(b.past(&repo), want);
    // 「외 N개」는 최근 14일 안에서 더 있는 수라서 오래된 것은 세지 않는다
    assert_eq!(b.calls.ok("devscan.road_past", json!([repo, TODAY]))["more"], 0);
}

#[test]
fn test_no_commits_is_no_past() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    assert_eq!(b.calls.ok("devscan.road_past", json!([repo, TODAY])), json!({"past": [], "more": 0}));
}

#[test]
fn test_past_reads_only_under_the_path() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "top", NOON, "");
    commit(&repo, "b", NOON, "sub");
    assert_eq!(b.past(&format!("{repo}/sub")), json!([{"text": "b 커밋", "day": TODAY}]));
    assert_eq!(b.past(&repo).as_array().unwrap().len(), 2);
}

// ---------- Roots ----------

#[test]
fn test_worktree_is_not_a_repo() {
    let mut b = Base::new();
    let repo = b.repo.clone();
    commit(&repo, "a", NOON, "");
    git(&repo, &["worktree", "add", "-q", &b.root.join("wt").to_string_lossy(), "-b", "side"], NOON);
    std::fs::create_dir(b.root.join("plain")).unwrap();
    let root = b.root.path().to_string_lossy().into_owned();
    assert_eq!(b.calls.ok("devscan.repos_under", json!([root])), json!([repo]));
}

#[test]
fn test_missing_root_is_empty() {
    let mut b = Base::new();
    let gone = b.root.join("없음").to_string_lossy().into_owned();
    assert_eq!(b.calls.ok("devscan.repos_under", json!([gone])), json!([]));
}

// ---------- ScanAll ----------

/// 진짜 git 으로 넘기며 부른 수를 세는 가짜 git 을 둔다.
fn scan_all_base() -> (Base, GitLog) {
    let mut b = Base::new();
    let calls = b.use_git(None);
    (b, calls)
}

fn counted(b: &mut Base, calls: &GitLog, paths: &[Option<&str>], day: &str) -> usize {
    let before = calls.call_count();
    b.scan_all(paths, day);
    calls.call_count() - before
}

#[test]
fn test_scan_all_adds_top_of_subfolder() {
    let (mut b, _calls) = scan_all_base();
    let repo = b.repo.clone();
    commit(&repo, "b", NOON, "sub");
    let sub = format!("{repo}/sub");
    let got = b.scan_all(&[Some(&sub)], TODAY);
    let mut keys: Vec<&String> = got.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, [&repo, &sub]);
}

#[test]
fn test_skips_empty_paths() {
    let (mut b, _calls) = scan_all_base();
    assert_eq!(b.scan_all(&[Some(""), None], TODAY)[""]["state"], json!("gone"));
}

#[test]
fn test_second_call_runs_no_git() {
    let (mut b, calls) = scan_all_base();
    let repo = b.repo.clone();
    commit(&repo, "a", NOON, "");
    b.monotonic(1000);
    assert!(counted(&mut b, &calls, &[Some(&repo)], TODAY) > 0);
    b.monotonic(1299);
    assert_eq!(counted(&mut b, &calls, &[Some(&repo)], TODAY), 0);
}

/// 뒤에서 도는 일이 끝나기를 5초까지 기다린다.
fn soon(mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..100 {
        if done() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    false
}

/// 5분이 지난 저장소는 기다리게 하지 않는다. 옛 결과를 바로 주고 뒤에서 다시 읽어, 다음에 부르면 새 결과가 나온다.
#[test]
fn test_expired_scan_answers_with_the_old_one_and_rereads_behind() {
    let (mut b, _calls) = scan_all_base();
    let repo = b.repo.clone();
    commit(&repo, "old", NOON, "");
    b.monotonic(1000);
    assert_eq!(b.scan_all(&[Some(&repo)], TODAY)[&repo]["subject"], json!("old 커밋"));
    commit(&repo, "new", "2026-11-06T13:00:00+09:00", "");
    b.monotonic(1301);
    assert_eq!(b.scan_all(&[Some(&repo)], TODAY)[&repo]["subject"], json!("old 커밋"));
    assert!(soon(|| b.scan_all(&[Some(&repo)], TODAY)[&repo]["subject"] == json!("new 커밋")), "뒤에서 읽은 새 결과가 나오지 않았다");
}

#[test]
fn test_rescans_after_keep_or_next_day() {
    let (mut b, calls) = scan_all_base();
    let repo = b.repo.clone();
    commit(&repo, "a", NOON, "");
    b.monotonic(1000);
    counted(&mut b, &calls, &[Some(&repo)], TODAY);
    b.monotonic(1301);
    let before = calls.call_count();
    b.scan_all(&[Some(&repo)], TODAY);
    assert!(soon(|| calls.call_count() > before), "5분 뒤에는 뒤에서 다시 읽는다");
    b.monotonic(1302);
    assert!(counted(&mut b, &calls, &[Some(&repo)], "2026-11-07") > 0);
}
