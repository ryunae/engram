//! 임시 폴더의 버리는 git 저장소에서만 돈다.
//! 사용자 git 설정과 금지어 목록은 읽지 않는다. 견본 값은 모두 지어낸 것이다.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use engram_testkit::{Checks, Tmp};

const TOOL: &str = env!("CARGO_BIN_EXE_check-boundary");
const NOREPLY: &str = "1+tester@users.noreply.github.com";
// 걸리는 견본은 조각으로 이어 붙인다. 이 파일은 경계 검사의 EXEMPT 목록에 없고, 운영 코드는 고치지 않는다
const HOME_ALICE: &str = concat!("/Us", "ers/alice");
const MAIL_ALICE: &str = concat!("alice", "@corp.co.kr");
const ACME: &str = concat!("com.", "acme.engram");
const LINUX_ALICE: &str = concat!("/ho", "me/alice");

/// 바깥 환경을 비우고 PATH 만 물려받는다.
fn env(cmd: &mut Command, root: &Path, extra: &[(&str, &str)]) -> (i32, String, String) {
    cmd.env_clear()
        .env("PATH", std::env::var("PATH").unwrap())
        .env("HOME", root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("LANG", "en_US.UTF-8")
        .envs(extra.iter().copied());
    let o = cmd.output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

struct Repo {
    dir: PathBuf,
    root: PathBuf,
}

impl Repo {
    fn new(root: &Tmp, name: &str) -> Repo {
        let r = Repo { dir: root.join(name), root: root.path().to_path_buf() };
        fs::create_dir(&r.dir).unwrap();
        r.git(&["init", "-q", "-b", "main"]);
        r.git(&["config", "user.name", "tester"]);
        r.git(&["config", "user.email", NOREPLY]);
        r
    }

    fn git_env(&self, args: &[&str], extra: &[(&str, &str)]) -> String {
        let (rc, out, err) = env(Command::new("git").args(args).current_dir(&self.dir), &self.root, extra);
        assert_eq!(rc, 0, "git {args:?}: {err}");
        out.trim().to_owned()
    }

    fn git(&self, args: &[&str]) -> String {
        self.git_env(args, &[])
    }

    fn write_bytes(&self, path: &str, bytes: &[u8]) {
        let p = self.dir.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
        self.git(&["add", path]);
    }

    fn write(&self, path: &str, text: &str) {
        self.write_bytes(path, text.as_bytes());
    }

    fn commit_as(&self, msg: &str, email: &str) -> String {
        self.git_env(&["commit", "-q", "-m", msg], &[("GIT_AUTHOR_EMAIL", email)]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn commit(&self) -> String {
        self.commit_as("commit", NOREPLY)
    }

    fn run_env(&self, args: &[&str], extra: &[(&str, &str)]) -> (i32, String) {
        let (rc, out, err) = env(Command::new(TOOL).args(args).current_dir(&self.dir), &self.root, extra);
        (rc, out + &err)
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        self.run_env(args, &[])
    }
}

/// 규칙 → (걸리는 줄, 통과하는 자리 표시 줄)
fn cases() -> Vec<(&'static str, String, &'static str)> {
    vec![
        ("home-path", format!("cd {HOME_ALICE}/engram"), "cd /Users/YOURNAME/engram"),
        ("launchd-label", format!("label {ACME}"), "label com.example.engram and github.com.mirror"),
        ("tailnet-host", concat!("open http://box.tail1234.t", "s.net/").into(), "open http://box.example.ts.net/"),
        ("cgnat-ip", concat!("listen 100.", "101.2.3.").into(), "listen 100.63.2.3, 10.0.0.1, net 100.64.0.0/10"),
        (
            "email",
            format!("mail {MAIL_ALICE}"),
            "mail a@example.com, 1+x@users.noreply.github.com, noreply@anthropic.com, postgresql@18.plist",
        ),
        ("age-key", format!("key age1{}", "q".repeat(58)), "key age1…"),
        ("home-path", format!("cd {LINUX_ALICE}/engram"), "cd /home/YOURNAME/engram, open https://a.example/home/x"),
        ("age-secret", format!("key AGE-SECRET-KEY-1{}", "Q".repeat(58)), "key AGE-SECRET-KEY-1…"),
        ("bot-token", format!("Bearer egt_{}", "0a".repeat(32)), "Bearer egt_…"),
        ("password", concat!("pass", "word = \"hunter2\"").into(), "password_file = \"~/.secrets/app.pw\"\npassword = \"$PW\""),
        ("password", concat!("url = postgres://app:", "hunter2@db/x").into(), "url = postgres://app@db/x"),
    ]
}

#[test]
fn check_boundary() {
    let root = Tmp::new("boundary-test");
    let mut t = Checks::new("test_check_boundary");

    let r = Repo::new(&root, "clean");
    r.write("README.md", "# demo\n깨끗한 글\n");
    r.commit();
    let (rc, out) = r.run(&["--tracked"]);
    t.check_d("C1 깨끗한 저장소는 0, 출력 없음", rc == 0 && out.is_empty(), &out);

    for (i, (rule, bad, good)) in cases().into_iter().enumerate() {
        let r = Repo::new(&root, &format!("rule-{i}-{rule}"));
        r.write("docs/a.txt", &format!("첫 줄\n{bad}\n"));
        r.write("docs/b.txt", &format!("{good}\n"));
        r.commit();
        let (rc, out) = r.run(&["--tracked"]);
        t.check_d(
            format!("R {rule} 걸린 줄만 경로:줄로 낸다"),
            rc == 1 && out.contains(&format!("docs/a.txt:2: {rule}")) && !out.contains("docs/b.txt"),
            &out,
        );
    }

    let r = Repo::new(&root, "rule-path");
    r.write(&format!("launchd/{ACME}.plist"), "<plist/>\n");
    r.commit();
    let (rc, out) = r.run(&["--tracked"]);
    t.check_d("R 경로 이름도 본다(줄 0)", rc == 1 && out.contains(&format!("launchd/{ACME}.plist:0: launchd-label")), &out);

    let term = "ZebraFruit";
    let r = Repo::new(&root, "deny");
    r.write("notes/x.md", "a\nb\n여기 zebrafruit 이 있다\n");
    r.write("zebrafruit-plan/y.md", "깨끗\n");
    r.commit();
    let lst = root.join("deny.txt");
    fs::write(&lst, format!("# 주석\n\n{term}\n")).unwrap();
    let lst_s = lst.to_string_lossy().into_owned();
    let (rc0, out0) = r.run(&["--tracked"]);
    t.check_d("D1 목록이 없으면 일반 규칙만 돈다", rc0 == 0, &out0);
    let (rc, out) = r.run_env(&["--tracked"], &[("ENGRAM_DENYLIST", &lst_s)]);
    t.check_d(
        "D2 금지어는 대소문자 없이 경로:줄과 규칙 이름만, 글자는 안 낸다",
        rc == 1
            && out.contains("notes/x.md:3: denylist")
            && out.contains("zebrafruit-plan/y.md:0: denylist")
            && !out.to_lowercase().replace("zebrafruit-plan/y.md", "").contains(&term.to_lowercase()),
        &out,
    );
    let d = root.join("denydir");
    fs::create_dir(&d).unwrap();
    fs::write(d.join("a.txt"), "nothing-here\n").unwrap();
    fs::write(d.join("b.generated.txt"), format!("{term}\n")).unwrap();
    r.git(&["config", "engram.denylist", &d.to_string_lossy()]);
    let (rc, out) = r.run(&["--tracked"]);
    t.check_d("D3 git config engram.denylist 디렉터리면 그 안 *.txt 를 합친다", rc == 1 && out.contains("notes/x.md:3: denylist"), &out);
    let (rc, out) = r.run_env(&["--tracked"], &[("ENGRAM_DENYLIST", &root.join("missing.txt").to_string_lossy())]);
    t.check_d("D4 가리킨 목록이 없으면 2(조용히 넘어가지 않는다)", rc == 2, &out);

    let whole = "가\u{2028}나";
    let r = Repo::new(&root, "deny-ls");
    r.write("part.md", "가 그리고 나\n");
    r.write(&format!("{whole}/whole.md"), "깨끗\n");
    r.commit();
    let lst = root.join("deny-ls.txt");
    fs::write(&lst, format!("# 주석\r\n{whole}\r\n")).unwrap();
    let lst_s = lst.to_string_lossy().into_owned();
    let ls_env = [("ENGRAM_DENYLIST", lst_s.as_str())];
    let (rc, out) = r.run_env(&["--tracked"], &ls_env);
    t.check_d(
        "D5 목록은 \\n 으로만 줄을 나눈다(U+2028 든 이름은 한 낱말, CRLF 의 \\r 은 지운다)",
        rc == 1 && out.contains(&format!("{whole}/whole.md:0: denylist")) && !out.contains("part.md"),
        &out,
    );

    let r = Repo::new(&root, "deny-ls-body");
    r.write("a.txt", "ok\n");
    r.commit();
    fs::write(r.dir.join("body.md"), format!("첫 줄\r\n앞\r뒤 {whole} 끝\r\n")).unwrap();
    fs::write(r.dir.join("frag.md"), "가\r\n나\r\n").unwrap();
    r.git(&["add", "body.md", "frag.md"]);
    let (rc, out) = r.run_env(&["--staged"], &ls_env);
    t.check_d(
        "D6 본문은 \\n 으로만 줄을 나눈다(U+2028 든 낱말을 잡고, 단독 \\r 은 줄을 나누지 않는다)",
        rc == 1 && out.contains("body.md:2: denylist") && !out.contains(whole),
        &out,
    );
    t.check_d("D6 본문에서 \\n 으로 쪼개진 조각은 잡지 않는다", !out.contains("frag.md"), &out);

    let r = Repo::new(&root, "deny-ls-push");
    r.write("a.txt", "ok\n");
    let base = r.commit();
    r.write("a.txt", &format!("ok\n앞 {whole} 뒤\n"));
    r.write("frag.md", "가\n나\n");
    let added = r.commit_as("본문을 고친다", NOREPLY);
    let (rc, out) = r.run_env(&["--push", &format!("{base}..{added}")], &ls_env);
    t.check_d("D7 패치의 더한 줄도 \\n 으로만 나눈다", rc == 1 && out.contains("a.txt:2: denylist") && !out.contains(whole), &out);
    t.check_d("D7 더한 줄에서 \\n 으로 쪼개진 조각은 잡지 않는다", !out.contains("frag.md"), &out);
    r.write("b.txt", "ok\n");
    let said = r.commit_as(&format!("제목\n\n앞 {whole} 뒤"), NOREPLY);
    r.write("c.txt", "ok\n");
    let split = r.commit_as("제목\n\n가\n나", NOREPLY);
    let (rc, out) = r.run_env(&["--push", &format!("{added}..{split}")], &ls_env);
    t.check_d(
        "D8 커밋 메시지도 \\n 으로만 나눈다",
        rc == 1 && out.contains(&format!("commit {}:3: denylist", &said[..12])) && !out.contains(whole),
        &out,
    );
    t.check_d("D8 메시지에서 \\n 으로 쪼개진 조각은 잡지 않는다", !out.contains(&format!("commit {}", &split[..12])), &out);

    let r = Repo::new(&root, "staged");
    r.write("a.txt", "ok\n");
    r.commit();
    fs::write(r.dir.join("a.txt"), format!("ok\ncd {HOME_ALICE}\n")).unwrap();
    let (rc, out) = r.run(&["--staged"]);
    t.check_d("S1 올리지 않은 고침은 --staged 가 안 본다", rc == 0, &out);
    r.git(&["add", "a.txt"]);
    let (rc, out) = r.run(&["--staged"]);
    t.check_d("S2 올린 파일의 위반은 1", rc == 1 && out.contains("a.txt:2: home-path"), &out);

    let r = Repo::new(&root, "push");
    r.write("a.txt", "ok\n");
    let base = r.commit();
    r.write("a.txt", &format!("ok\nmail {MAIL_ALICE}\n"));
    r.commit();
    r.write("a.txt", "ok\n");
    let tip = r.commit();
    let (rc, out) = r.run(&["--push", &format!("{base}..{tip}")]);
    t.check_d("P1 중간 커밋에서 더했다 지운 줄도 역사에 남으니 잡는다", rc == 1 && out.contains("a.txt:2: email"), &out);
    r.write("b.txt", "ok\n");
    let leak = r.commit_as("commit", MAIL_ALICE);
    let (rc, out) = r.run(&["--push", &format!("{tip}..{leak}")]);
    t.check_d(
        "P2 noreply 가 아닌 작성자 이메일은 1",
        rc == 1 && out.contains(&format!("commit {}:0: author-email", &leak[..12])) && !out.contains("alice"),
        &out,
    );
    r.write("c.txt", "ok\n");
    let msg = r.commit_as(&format!("제목\n\n경로 {HOME_ALICE} 를 고친다"), NOREPLY);
    let (rc, out) = r.run(&["--push", &format!("{leak}..{msg}")]);
    t.check_d("P3 커밋 메시지도 본다", rc == 1 && out.contains(&format!("commit {}:3: home-path", &msg[..12])), &out);
    r.write("d.txt", "ok\n");
    let good = r.commit_as("깨끗한 커밋\n\nCo-Authored-By: Claude <noreply@anthropic.com>", NOREPLY);
    let (rc, out) = r.run(&["--push", &format!("{msg}..{good}")]);
    t.check_d("P4 깨끗한 커밋 범위는 0", rc == 0 && out.is_empty(), &out);
    let (rc, out) = r.run(&["--push", &good]);
    t.check_d("P5 '..' 없는 범위는 원격에 없는 커밋 전부(원격 없음 → 처음부터)", rc == 1 && out.contains("author-email"), &out);
    // 원격 추적 ref 에 이미 있는 커밋은 범위 안이어도 안 본다(origin/main 에 들어간 머지 커밋)
    r.git(&["update-ref", "refs/remotes/origin/main", &msg]);
    let (rc, out) = r.run(&["--push", &format!("{base}..{good}")]);
    t.check_d("P6 원격에 이미 있는 커밋은 범위 안이어도 빼고 본다", rc == 0 && out.is_empty(), &out);
    // 머지 입구(--commits)는 원격에 있어도 범위 그대로 본다. 클라우드에서 밀어 올린 커밋을 main 전에 잡는다
    r.git(&["update-ref", "refs/remotes/origin/main", &leak]);
    let (rc, out) = r.run(&["--commits", &format!("{tip}..{leak}")]);
    t.check_d("M1 --commits 는 원격에 있는 커밋도 본다", rc == 1 && out.contains("author-email"), &out);
    let (rc, out) = r.run(&["--push", &format!("{tip}..{leak}")]);
    t.check_d("M2 같은 범위를 --push 는 원격에 있어 빼고 본다", rc == 0 && out.is_empty(), &out);
    r.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    r.write("e.txt", "ok\n");
    let agent = r.commit_as("클라우드 커밋", "noreply@anthropic.com");
    let (rc, out) = r.run(&["--commits", &format!("{good}..{agent}")]);
    t.check_d("M3 클라우드 세션 작성자 noreply@anthropic.com 은 받는다", rc == 0 && out.is_empty(), &out);
    r.write("f.txt", "ok\n");
    let other = r.commit_as("다른 주소", &format!("noreply{}anthropic.com.evil.example", "@"));
    let (rc, out) = r.run(&["--commits", &format!("{agent}..{other}")]);
    t.check_d("M4 그 주소는 통째로만 받는다(뒤에 붙인 도메인은 막음)", rc == 1 && out.contains("author-email"), &out);
    // PR 제목과 본문(bin/engram-merge 가 표준 입력으로 넘긴다)
    let stdin = |text: &str| {
        let f = root.join("pr-text.txt");
        fs::write(&f, text).unwrap();
        let (rc, out, err) = env(Command::new(TOOL).arg("--stdin").stdin(fs::File::open(&f).unwrap()).current_dir(&r.dir), &r.root, &[]);
        (rc, out + &err)
    };
    let (rc, out) = stdin(&format!("제목\n\n시험: cd {HOME_ALICE}/engram\n"));
    t.check_d("S1 --stdin 은 표준 입력의 글을 줄 번호와 함께 본다", rc == 1 && out.contains("stdin:3: home-path"), &out);
    let (rc, out) = stdin("제목\n\n시험: cd /Users/YOURNAME/engram\n");
    t.check_d("S2 깨끗한 글은 0", rc == 0 && out.is_empty(), &out);

    // PR 본문 첫 줄 출처 주석(--pr-text). 로그인이 금지어여도 꼭 그 모양, 그 자리면 받는다
    let login = "octo-fig";
    let pr_deny = root.join("pr-deny.txt");
    fs::write(&pr_deny, format!("{login}\n")).unwrap();
    let pr_deny_s = pr_deny.to_string_lossy().into_owned();
    let pr_text = |mode: &str, text: &str| {
        let f = root.join("pr-text.txt");
        fs::write(&f, text).unwrap();
        let (rc, out, err) = env(
            Command::new(TOOL).arg(mode).stdin(fs::File::open(&f).unwrap()).current_dir(&r.dir),
            &r.root,
            &[("ENGRAM_DENYLIST", &pr_deny_s)],
        );
        (rc, out + &err)
    };
    let attr = |login: &str| format!("<!-- claude-projects-attribution: {{\"github_login\":\"{login}\"}} -->");
    let (rc, out) = pr_text("--pr-text", &format!("제목\n{}\n_요청: 사람_\n\n본문\n", attr(login)));
    t.check_d("P1 본문 첫 줄 출처 주석의 로그인은 금지어여도 받는다", rc == 0 && out.is_empty(), &out);
    let (rc, out) = pr_text("--pr-text", &format!("제목\r\n{}\r\n본문\r\n", attr(login)));
    t.check_d("P2 GitHub 가 준 CRLF 줄도 같다", rc == 0 && out.is_empty(), &out);
    let (rc, out) = pr_text("--pr-text", &format!("제목\n본문\n{}\n", attr(login)));
    t.check_d("P3 다른 줄에 있으면 막는다", rc == 1 && out.contains("stdin:3: denylist"), &out);
    let (rc, out) = pr_text("--stdin", &format!("제목\n{}\n", attr(login)));
    t.check_d("P4 --stdin 은 예외 없이 본다", rc == 1 && out.contains("stdin:2: denylist"), &out);
    let (rc, out) = pr_text("--pr-text", &format!("{login} 고침\n{}\n", attr(login)));
    t.check_d("P5 제목의 로그인은 막는다", rc == 1 && out.contains("stdin:1: denylist") && !out.contains("stdin:2:"), &out);
    for (n, bad) in [
        format!(" {}", attr(login)),
        format!("{} 그리고 {login}", attr(login)),
        format!("<!-- claude-projects-attribution: {{\"github_login\":\"{login}\",\"x\":\"{login}\"}} -->"),
        attr(&format!("{login} {login}")),
        attr(&format!("{login}--x")),
    ]
    .iter()
    .enumerate()
    {
        let (rc, out) = pr_text("--pr-text", &format!("제목\n{bad}\n"));
        t.check_d(format!("P6.{n} 모양이 조금이라도 다르면 막는다"), rc == 1 && out.contains("stdin:2: denylist"), &out);
    }
    let (rc, out) = pr_text("--pr-text", &format!("제목\n{}\n", attr(&format!("x{}", "@corp.co.kr"))));
    t.check_d("P7 로그인 자리에 로그인 아닌 글은 받지 않는다", rc == 1 && out.contains("stdin:2:"), &out);

    let hooks = Path::new(engram_ops::root()).join(".githooks");
    let h = Repo::new(&root, "hooks");
    let remote = root.join("remote.git");
    let (rc, _, err) = env(Command::new("git").args(["init", "-q", "--bare"]).arg(&remote), root.path(), &[]);
    assert_eq!(rc, 0, "{err}");
    h.git(&["remote", "add", "origin", &remote.to_string_lossy()]);
    h.git(&["config", "core.hooksPath", &hooks.to_string_lossy()]);
    fs::create_dir(h.dir.join("bin")).unwrap();
    fs::copy(TOOL, h.dir.join("bin/check-boundary")).unwrap();
    h.git(&["add", "bin/check-boundary"]);
    h.commit();
    // 훅의 출력은 git 이 stderr 로 돌린다
    let hook = |args: &[&str]| {
        let (rc, out, err) = env(Command::new("git").args(args).current_dir(&h.dir), root.path(), &[]);
        (rc, out + &err)
    };

    h.write("a.txt", &format!("cd {HOME_ALICE}\n"));
    let (rc, out) = hook(&["commit", "-q", "-m", "x"]);
    t.check_d("H1 pre-commit 이 올린 위반을 막는다", rc != 0 && out.contains("a.txt:1: home-path"), &out);
    h.write("a.txt", "ok\n");
    h.commit_as("commit", MAIL_ALICE);
    let (rc, out) = hook(&["push", "-q", "origin", "main"]);
    t.check_d("H2 pre-push 가 새 브랜치의 noreply 아닌 작성자를 막는다", rc != 0 && out.contains("author-email"), &out);
    hook(&["push", "-q", "--no-verify", "origin", "main"]);
    h.write("b.txt", "ok\n");
    h.commit();
    let (rc, out) = hook(&["push", "-q", "origin", "main"]);
    t.check_d("H3 이미 있는 브랜치는 원격 이후 커밋만 본다(원격에 있는 위반은 다시 안 막음)", rc == 0, &out);
    h.write("c.txt", "ok\n");
    h.commit_as("commit", MAIL_ALICE);
    let (rc, out) = hook(&["push", "-q", "origin", "main"]);
    t.check_d("H4 원격 이후의 위반은 막는다", rc != 0 && out.matches("author-email").count() == 1, &out);

    let (rc, out) = r.run(&[]);
    t.check_d("U1 방식이 없으면 2", rc == 2, &out);
    let (rc, out) = r.run(&["--push", "nope..nada"]);
    t.check_d("U2 없는 범위는 2", rc == 2, &out);
    let (rc, _, err) = env(Command::new(TOOL).arg("--tracked").current_dir(root.path()), root.path(), &[]);
    t.check_d("U3 git 저장소 밖이면 2", rc == 2, &err);
}
