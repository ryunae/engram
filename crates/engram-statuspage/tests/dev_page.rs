//! 개발 보드(/dev?repo=). 가짜 API 와 임시 git 저장소를 쓴다. 시각은 진짜 시계(KST)다.
//! 화면 프로세스가 시험마다 새것이라 devscan 저장은 시험마다 비어 있다.
//!
//! Chrome 으로 보는 시험은 `browser_dev_board.rs` 에 있다.

mod common;

use common::pages::*;
use engram_testkit::time::Dt;
use engram_testkit::{Value, json};

fn quiet() -> Value {
    json!({"now": [], "check": []})
}

fn now() -> String {
    dev_at(0)
}

fn old() -> String {
    dev_at(40)
}

/// `DevCase`: 저장소 폴더와 `view` 의 기본값.
struct Dev(Repos);

impl Dev {
    fn new() -> Dev {
        Dev(Repos::new())
    }

    fn repo(&self, name: &str, n: usize) -> String {
        self.0.repo(name, n, &now(), None)
    }

    fn repo_at(&self, name: &str, n: usize, when: &str) -> String {
        self.0.repo(name, n, when, None)
    }

    /// `view(lanes, tasks, logs, work=QUIET, path="/dev", dev_root=True)` 의 본문.
    fn view(&self, lanes: Vec<Value>, tasks: Vec<Value>, logs: Vec<Value>, work: Option<Value>, path: &str) -> (u16, String) {
        self.0.site(lanes, tasks, logs, work, true).get(path)
    }

    fn body(&self, lanes: Vec<Value>, tasks: Vec<Value>) -> String {
        self.view(lanes, tasks, Vec::new(), Some(quiet()), "/dev").1
    }
}

fn ln(id: i64, path: &str) -> Value {
    lane(id, Some(path), "진행중", None)
}

fn ln_s(id: i64, path: &str, status: &str) -> Value {
    lane(id, Some(path), status, None)
}

/// `quote(s)`: 영숫자와 `_.-~/` 밖은 `%XX`.
fn quote(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"_.-~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

// ---- Todo ----

// ---- Recent ----

// ---- Lanes ----

/// 로드맵 보기의 「지나온 것」: 첫 부모 줄의 PR 제목과 바로 넣은 커밋 제목을 오래된 것부터 준다. 가지 안의 커밋과 가지를 합친 흔적은 뺀다.
#[test]
fn test_road_past_reads_pr_titles_and_direct_commits() {
    let d = Dev::new();
    let repo = d.repo_at("a", 1, &old());
    let (path, when) = (std::path::Path::new(&repo), now());
    say(path, "바로 넣은 일", &when);
    for (branch, subject, body) in [("x", "Merge pull request #7 from o/x", "쉬운 PR 제목"), ("y", "Merge branch 'y'", "")] {
        git(path, &["checkout", "-q", "-b", branch], &when);
        say(path, "가지 안의 커밋", &when);
        git(path, &["checkout", "-q", "main"], &when);
        git(path, &["merge", "-q", "--no-ff", branch, "-m", subject, "-m", body], &when);
    }
    let (y, m, day) = Dt::now_kst().ymd();
    let today = format!("{y:04}-{m:02}-{day:02}");
    let got = common::Calls::new().ok("devscan.road_past", json!([repo, today]));
    let titles: Vec<&str> = got["past"].as_array().unwrap().iter().map(|p| p["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["c0 커밋", "바로 넣은 일", "쉬운 PR 제목"]); // 오래된 것도 자리가 남으면 나온다
    assert_eq!(got["past"][1]["day"], json!(today));
    // 머지 시각(초). 화면이 그날 0시가 아니라 이 시각으로 「새로」를 가린다
    let t = got["past"][1]["t"].as_i64().unwrap_or(0);
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    assert!((unix - t).abs() < 86_400, "{t}"); // 시험 커밋은 오늘 날짜다
    assert_eq!(got["more"], 0);
    // 최근 것이 하나도 없어도 가장 새로운 것들이 나온다
    let quiet = common::Calls::new().ok("devscan.road_past", json!([d.repo_at("b", 2, &old()), today]));
    let titles: Vec<&str> = quiet["past"].as_array().unwrap().iter().map(|p| p["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["c0 커밋", "c1 커밋"]);
    // 저장소가 아니면 빈 목록이다
    assert_eq!(common::Calls::new().ok("devscan.road_past", json!(["/없는/곳", today])), json!({"past": [], "more": 0}));
}

/// `bin/engram-merge` 는 머지 제목을 「PR #N 머지」로 쓰고 PR 제목은 본문에 둔다.
#[test]
fn test_road_past_reads_titles_of_engram_merge() {
    let d = Dev::new();
    let repo = d.repo_at("a", 1, &old());
    let (path, when) = (std::path::Path::new(&repo), now());
    for (branch, subject, body) in [("x", "PR #7 머지", "쉬운 PR 제목"), ("y", "PR #8 머지", "")] {
        git(path, &["checkout", "-q", "-b", branch], &when);
        say(path, "가지 안의 커밋", &when);
        git(path, &["checkout", "-q", "main"], &when);
        git(path, &["merge", "-q", "--no-ff", branch, "-m", subject, "-m", body], &when);
    }
    let (y, m, day) = Dt::now_kst().ymd();
    let got = common::Calls::new().ok("devscan.road_past", json!([repo, format!("{y:04}-{m:02}-{day:02}")]));
    let titles: Vec<&str> = got["past"].as_array().unwrap().iter().map(|p| p["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["c0 커밋", "쉬운 PR 제목", "PR #8 머지"]); // 본문이 없으면 제목이라도 보인다
}

// ---- Free ----

#[test]
fn test_free_repos_count_in_default_only() {
    let d = Dev::new();
    d.repo("free", 1);
    let kept = d.repo_at("kept", 1, &old());
    let (_, body) = d.view(vec![ln_s(1, &kept, "보관")], Vec::new(), Vec::new(), Some(quiet()), &format!("/dev?status={}", quote("보관")));
    assert_not_in(&body, "행 없는 저장소");
}

// ---- Safety ----

#[test]
fn test_nav_has_dev() {
    // pages.nav_icon("/dev"): NAV_ICONS 의 이름
    let body = Dev::new().body(Vec::new(), Vec::new());
    assert_in(&body, &format!(r#"<a href="/dev" class="on" aria-current="page">{}개발</a>"#, icon("git-branch")));
}

// ---- Board ----

/// `/work/board?repo=…` 의 답 하나.
fn board_of(todo: i64, done: i64) -> Value {
    json!({"items": [], "outside": [], "more": 0, "counts": {"todo": todo, "doing": 0, "review": 0, "blocked": 0, "done": done}, "logs": []})
}

fn repo_task(id: i64, repo: &str) -> Value {
    row(id, &format!("일 {id}"), "ready", json!({"project_id": 99, "props": {"repo": repo}}))
}

/// 남은 일 둘인 o/a, 하나인 o/b.
fn two_repos() -> Vec<Value> {
    vec![repo_task(1, "o/a"), repo_task(2, "o/a"), repo_task(3, "o/b")]
}

fn moved_to(site: &Site, path: &str) -> String {
    let r = site.fetch(path);
    assert!(matches!(r.status, 302 | 303), "{path} -> {}", r.status);
    r.header("Location").unwrap().to_owned()
}

#[test]
fn test_dev_board_carries_data() {
    let d = Dev::new();
    let site = d.0.site_plus(Vec::new(), two_repos(), Some(quiet()), routes([("/work/board?repo=o%2Fa", board_of(2, 5))]));
    let (code, body) = site.get("/dev?repo=o/a");
    let data = dev_boot(&body);
    assert_eq!(code, 200);
    assert_eq!(data["repo"], "o/a");
    assert_eq!(data["board"]["counts"]["done"], 5);
}

#[test]
fn test_board_down_keeps_git() {
    let d = Dev::new();
    let path = d.0.repo("a", 3, &now(), Some("o/a"));
    let site =
        d.0.site_plus(vec![ln(5, &path)], two_repos(), Some(quiet()), put_err(Routes::new(), "/work/board?repo=o%2Fa", 503, json!({})));
    let (code, body) = site.get("/dev?repo=o/a");
    let data = dev_boot(&body);
    assert_eq!(code, 200);
    assert_eq!(data["board"], Value::Null);
    assert_eq!(data["git"]["total"], 3);
    assert_eq!(data["merged"].as_array().unwrap().len(), 3); // 머지 없이 바로 넣은 커밋도 지나온 길에 든다
    assert!(data["merged"][0]["t"].is_i64(), "{}", data["merged"][0]);
}

#[test]
fn test_check_elsewhere() {
    let d = Dev::new();
    let check = |id: i64, repo: &str| row(id, "확인할 일", "review", json!({"props": {"repo": repo, "pr": "https://example.test/pull/1"}}));
    let work = json!({"now": [], "check": [check(11, "o/b"), check(12, "o/b"), check(13, "o/a")]});
    let site = d.0.site_plus(Vec::new(), two_repos(), Some(work), routes([("/work/board?repo=o%2Fa", board_of(2, 0))]));
    let (_, body) = site.get("/dev?repo=o/a");
    assert_eq!(dev_boot(&body)["check_elsewhere"], json!([{"repo": "o/b", "n": 2}]));
    assert_in(&body, "다른 저장소에서 확인 대기 2");
    assert_in(&body, r#"href="/dev?repo=o%2Fb""#);
}

#[test]
fn test_dev_json_same_data() {
    let d = Dev::new();
    let site = d.0.site_plus(Vec::new(), two_repos(), Some(quiet()), routes([("/work/board?repo=o%2Fa", board_of(2, 0))]));
    let page = dev_boot(&site.get("/dev?repo=o/a").1);
    let r = site.fetch("/dev.json?repo=o/a");
    assert_eq!(r.status, 200);
    assert_eq!(r.json(), page);
}

/// git 줄의 문서 검사: 원격 기본 가지 기준. 원격 가지가 없으면 붙이지 않는다.
#[test]
fn test_git_line_docs() {
    let d = Dev::new();
    let (good, bad, local) = (
        d.0.repo("good", 1, &now(), Some("o/good")),
        d.0.repo("bad", 1, &now(), Some("o/bad")),
        d.0.repo("local", 1, &now(), Some("o/local")),
    );
    let contract = format!("{}\n", engram_cli::repodocs::CONTRACT);
    let arch = ["무엇", "구성", "자료 흐름", "바깥 연결", "배포", "고칠 때 볼 곳"].map(|n| format!("## {n}\n")).join("\n");
    let sets = [
        (&good, vec![("AGENTS.md", &contract), ("docs/architecture.md", &arch)]),
        (&bad, vec![("AGENTS.md", &contract)]),
        (&local, vec![("AGENTS.md", &contract)]),
    ];
    for (repo, files) in sets {
        let top = std::path::Path::new(repo.as_str());
        for (rel, body) in files {
            std::fs::create_dir_all(top.join(rel).parent().unwrap()).unwrap();
            std::fs::write(top.join(rel), body).unwrap();
        }
        git(top, &["add", "."], &now());
        git(top, &["commit", "-q", "-m", "문서"], &now());
        if repo != &local {
            git(top, &["update-ref", "refs/remotes/origin/main", "HEAD"], &now());
            git(top, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"], &now());
        }
    }
    let site = d.0.site_plus(Vec::new(), Vec::new(), Some(quiet()), Routes::new());
    assert_in(&site.get("/dev?repo=o/good").1, "커밋 2 | 구조 문서 최신 | 문서 검사 통과");
    let bad = site.get("/dev?repo=o/bad").1;
    assert_in(&bad, r#"title="docs/architecture.md 가 없다""#);
    assert_in(&bad, " | 문서 검사 1건");
    assert_not_in(&site.get("/dev?repo=o/local").1, "문서 검사");
}

#[test]
fn test_board_page_escapes() {
    let d = Dev::new();
    let path = d.0.repo("a", 0, &now(), Some("o/a"));
    say(path.as_ref(), "<script>커밋</script>", &now());
    let work = json!({"now": [], "check": [row(2, "확인", "review", json!({"props": {"repo": "o/<b>"}}))]});
    let site = d.0.site_plus(Vec::new(), vec![repo_task(1, "o/a")], Some(work), Routes::new());
    let body = site.get("/dev?repo=o/a").1;
    assert_not_in(&body, "<script>커밋");
    assert_not_in(&body, "o/<b>");
    assert_eq!(dev_boot(&body)["merged"][0]["title"], "<script>커밋</script>"); // 자료에는 글자 그대로, 그리는 쪽이 escape 한다
}

#[test]
fn test_bidi_marks_are_dropped_from_merged() {
    let d = Dev::new();
    let path = d.0.repo("a", 0, &now(), Some("o/a"));
    say(path.as_ref(), "앞\u{202e}뒤", &now());
    let site = d.0.site_plus(Vec::new(), Vec::new(), Some(quiet()), Routes::new());
    let body = site.get("/dev?repo=o/a").1;
    assert_not_in(&body, "\u{202e}");
    assert_eq!(dev_boot(&body)["merged"][0]["title"], "앞뒤");
}

// ---- Picker ----

/// `/dev` 의 카드 주소 차례.
fn card_hrefs(body: &str) -> Vec<String> {
    body.split(r#"<a class="dbcard" href=""#).skip(1).map(|x| x.split('"').next().unwrap().to_owned()).collect()
}

/// `/dev` 는 저장소 고르기 화면이다. 카드는 마지막 변경이 늦은 저장소부터, 손볼 것은 막힘·검토·만료.
#[test]
fn test_dev_lists_repo_cards() {
    let d = Dev::new();
    let blocked = row(4, "막힌 일", "blocked", json!({"project_id": 99, "props": {"repo": "o/a"}}));
    let tasks = vec![repo_task(1, "o/a"), blocked, repo_task(3, "o/b")];
    let logs = vec![json!({"title": "방금", "at": now(), "repo": "o/b", "project_id": 99})];
    let site = d.0.site(Vec::new(), tasks, logs, Some(quiet()), true);
    let (code, body) = site.get("/dev");
    assert_eq!(code, 200);
    assert_eq!(card_hrefs(&body), ["/dev?repo=o%2Fb", "/dev?repo=o%2Fa"]);
    assert_in(&body, "남은 일 2 | 확인할 일 1");
    assert_not_in(&body, "id=\"dbdata\"");
}

/// 작업판 일이 없는 저장소도 이 맥에 폴더가 있으면 카드로 나온다. 작업판 개요를 못 읽어도 그렇다.
#[test]
fn test_picker_lists_git_repos() {
    let d = Dev::new();
    d.0.repo("quiet", 3, &now(), Some("o/quiet"));
    let site =
        Site::with(routes([("/work/now", quiet())]), Opts { dev_root: Some(d.0.root().to_string_lossy().into_owned()), ..Opts::default() });
    let (code, body) = site.get("/dev");
    assert_eq!((code, card_hrefs(&body)), (200, vec!["/dev?repo=o%2Fquiet".to_owned()]));
    assert!(!body.contains("작업판 일 없음"), "일이 없는 저장소 카드는 그 줄이 없다");
    assert_in(&body, "커밋 3");
}

#[test]
fn test_bad_repo_goes_to_picker() {
    let d = Dev::new();
    let site = d.0.site_plus(Vec::new(), two_repos(), Some(quiet()), Routes::new());
    assert_eq!(moved_to(&site, "/dev?repo=%3Cb%3E"), "/dev");
    assert_eq!(moved_to(&site, "/dev?repo=o/none"), "/dev");
}

/// 보드 머리: 고르기 화면으로 돌아가는 링크가 맨 위, 드롭다운과 쓰기 거절 줄은 없다.
#[test]
fn test_board_header() {
    let d = Dev::new();
    let rejects = json!({"days": 7, "total": 5, "recent": [], "by": [{"reason": "version_conflict", "actor": "mybot", "n": 5}]});
    let extra = routes([("/work/board?repo=o%2Fa", board_of(2, 0)), ("/rejects", rejects)]);
    let body = d.0.site_plus(Vec::new(), two_repos(), Some(quiet()), extra).get("/dev?repo=o/a").1;
    assert_in(&body, r##"<a class="dbback" href="/dev"><svg class="i" aria-hidden="true"><use href="#i-chevron-left"/></svg>저장소</a>"##);
    assert_not_in(&body, "id=\"dbrepo\"");
    assert_not_in(&body, "쓰기 거절");
    let main = body.split(r#"<main id="main">"#).nth(1).unwrap();
    assert!(main.find("dbback").unwrap() < main.find("<h1>").unwrap(), "돌아가기 링크가 제목보다 위");
}
