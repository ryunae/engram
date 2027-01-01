//! 드라이브 우편함(`engram-inbox`). 시험 DB(`rt_`)에 진짜 API 를 빈 포트로 띄우고, 임시 폴더를 드라이브 폴더로 삼아
//! 실행 파일을 몇 차례 돌린다. 넣기, 기다리기, 못 넣음과 까닭, 되풀이, 가린 프로젝트, 읽을 것 목록, 장애 기록을 본다.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{conf, start_api};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, json};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// 토큰을 DB 에 넣고 원문을 파일에 쓴다.
fn token(db: &TestDb, n: u8, actor: &str, scope: &str, file: &Path) {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    db.scalar(&format!("select auth.token_new('{actor}', array['{scope}']::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    fs::write(file, format!("{raw}\n")).unwrap();
}

fn table(pairs: &[(&str, &str)]) -> toml::Value {
    toml::Value::Table(pairs.iter().map(|(k, v)| ((*k).to_owned(), toml::Value::String((*v).to_owned()))).collect())
}

fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> =
        fs::read_dir(dir).map_or_else(|_| Vec::new(), |d| d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect());
    out.sort();
    out
}

struct Run {
    cfg: PathBuf,
}

impl Run {
    /// (종료 코드, 표준 출력)
    fn go(&self, extra: &[&str]) -> (i32, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_engram-inbox")).arg("--config").arg(&self.cfg).args(extra).output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
    }
}

#[test]
fn inbox_rounds() {
    let db = TestDb::migrated("inbox");
    let tmp = Tmp::new("inbox");
    let drive = tmp.join("drive");
    let state = tmp.join("state");
    fs::create_dir_all(drive.join("받을 것")).unwrap();
    fs::create_dir_all(&state).unwrap();
    let (work_file, read_file) = (tmp.join("inbox-work"), tmp.join("inbox-read"));
    token(&db, 1, "claude-cloud", "work", &work_file);
    token(&db, 2, "claude-cloud", "remote", &read_file);
    let inbox = table(&[
        ("dir", &drive.to_string_lossy()),
        ("actor", "claude-cloud"),
        ("token_file", &work_file.to_string_lossy()),
        ("read_token_file", &read_file.to_string_lossy()),
    ]);
    let paths = table(&[("state_dir", &state.to_string_lossy())]);
    let actors = toml::Value::Array(["mybot", "user", "claude-cloud"].iter().map(|a| toml::Value::String((*a).to_owned())).collect());
    let mut over = vec![("engram_actors", actors), ("owner_actor", "user".into()), ("inbox", inbox), ("paths", paths)];
    let host = base().primary_host().to_owned();
    let api =
        start_api(&conf(&tmp, "engram.toml", None, &over), Some(&db.name), &[("ENGRAM_SELF_HOST", host.as_str())], &tmp.join("api.log"));
    // 우편함은 띄운 API 에 붙는다(바탕 설정의 engram_url 은 운영 포트다)
    over.push(("engram_url", format!("http://127.0.0.1:{}", api.port).into()));
    let cfg = conf(&tmp, "inbox.toml", None, &over);
    for (key, name) in [("p1", "가게"), ("p2", "비밀 가게")] {
        let (st, out) = api.post("/project", &json!({"actor": "mybot", "name": name, "source_key": key, "subkind": "project"}));
        assert!(st == 200 || st == 201, "{out}");
    }
    db.scalar(
        "do $$ begin perform set_config('engram.owner', 'on', true); end $$; \
         update core.items set tags = array['민감'] where kind = 'project' and title = '비밀 가게' returning 1",
    )
    .unwrap();
    let run = Run { cfg };
    let put = |name: &str, body: &str| fs::write(drive.join("받을 것").join(name), body).unwrap();

    // 1차: 넣기, 기다리기, 못 넣음
    put("a-start.json", r#"{"v":1,"kind":"start","key":"K1","title":"표 만들기","repo":"o/r","project":"가게","text":"시작해요"}"#);
    put("b-post.json", r#"{"v":1,"kind":"post","key":"K1","n":2,"text":"중간 글","pr":"https://github.com/o/r/pull/9"}"#);
    put("c-early.json", r#"{"v":1,"kind":"post","key":"K2","n":2,"text":"먼저 온 글"}"#);
    put("d-field.json", r#"{"v":1,"kind":"post","key":"K1","n":3,"text":"x","actor":"user"}"#);
    put("e-secret.json", r#"{"v":1,"kind":"start","key":"K3","title":"몰래","project":"비밀 가게"}"#);
    put("f-big.json", &format!(r#"{{"v":1,"kind":"post","key":"K1","n":4,"text":"{}"}}"#, "가".repeat(30_000)));
    put(".숨은 파일", "아무거나");
    let (rc, out) = run.go(&[]);
    assert_eq!(rc, 1, "{out}");
    assert_eq!(names(&drive.join("받을 것")), [".숨은 파일", "c-early.json"], "{out}");
    assert_eq!(names(&drive.join("넣음")), ["a-start.json", "b-post.json"]);
    assert_eq!(
        names(&drive.join("못 넣음")),
        ["d-field.json", "d-field.json.까닭.txt", "e-secret.json", "e-secret.json.까닭.txt", "f-big.json", "f-big.json.까닭.txt"]
    );
    let why = |n: &str| fs::read_to_string(drive.join("못 넣음").join(format!("{n}.까닭.txt"))).unwrap();
    assert_eq!(why("d-field.json"), "모르는 칸: actor\n");
    // 가린 프로젝트는 없는 프로젝트와 같은 까닭이다
    assert_eq!(why("e-secret.json"), "unknown_project\n");
    assert_eq!(why("f-big.json"), "64KB 넘음\n");
    let id: i64 = db.scalar("select id from core.items where kind = 'task' and title = '표 만들기'").unwrap().parse().unwrap();
    assert_eq!(db.scalar("select count(*) from core.items where kind = 'task'").unwrap(), "1");
    assert_eq!(
        db.scalar(&format!(
            "select props ->> 'repo' || ' ' || (props ->> 'ref') || ' ' || (props ->> 'pr') from core.items where id = {id}"
        ))
        .unwrap(),
        "o/r K1 https://github.com/o/r/pull/9"
    );
    let logs =
        db.scalar(&format!("select string_agg(d.text, '|' order by d.id) from core.documents d where d.work_item_id = {id}")).unwrap();
    assert!(logs.contains("중간 글"), "{logs}");
    let saved = fs::read_to_string(state.join("inbox.json")).unwrap();
    assert!(saved.contains(&format!("{id}")), "{saved}");
    let list = fs::read_to_string(drive.join("읽을 것/작업판.txt")).unwrap();
    assert!(list.starts_with("엔그램 작업판의 열린 일. 맥이 "), "{list}");
    assert!(list.contains(&format!("\n## o/r\n- #{id} 표 만들기 | 검토 | claude-cloud | https://github.com/o/r/pull/9\n")), "{list}");
    let incidents = fs::read_to_string(state.join("incidents.tsv")).unwrap();
    assert!(incidents.contains("\tinbox\tfail\t못 넣음 d-field.json (모르는 칸: actor)"), "{incidents}");

    // 2차: 기다리던 글이 시작 뒤에 들어가고, 같은 파일이 다시 와도 한 번만 들어간다. 끝내기
    put("g-start.json", r#"{"v":1,"kind":"start","key":"K2","title":"메뉴판 고치기","project":"가게"}"#);
    put("h-again.json", r#"{"v":1,"kind":"start","key":"K1","title":"표 만들기","repo":"o/r","project":"가게","text":"시작해요"}"#);
    put("i-again.json", r#"{"v":1,"kind":"post","key":"K1","n":2,"text":"중간 글","pr":"https://github.com/o/r/pull/9"}"#);
    put("j-done.json", r#"{"v":1,"kind":"done","key":"K1","n":3,"evidence":"https://github.com/o/r/pull/9","text":"끝냈어요"}"#);
    let before = list;
    let (rc, out) = run.go(&[]);
    assert_eq!(rc, 0, "{out}");
    assert_eq!(names(&drive.join("받을 것")), [".숨은 파일"], "{out}");
    assert_eq!(names(&drive.join("넣음")).len(), 7);
    assert_eq!(db.scalar("select count(*) from core.items where kind = 'task'").unwrap(), "2");
    let menu = db.scalar("select id from core.items where kind = 'task' and title = '메뉴판 고치기'").unwrap();
    let early =
        db.scalar(&format!("select count(*) from core.documents where work_item_id = {menu} and text like '%먼저 온 글%'")).unwrap();
    assert_eq!(early, "1");
    assert_eq!(
        db.scalar(&format!("select count(*) from core.documents where work_item_id = {id} and text like '%중간 글%'")).unwrap(),
        "1"
    );
    assert_eq!(db.scalar(&format!("select status from core.state_at('infinity') where id = {id}")).unwrap(), "done");
    let list = fs::read_to_string(drive.join("읽을 것/작업판.txt")).unwrap();
    assert!(list.ends_with("\n\n열린 일 없음\n"), "{list}");
    assert_ne!(list, before);
    assert!(fs::read_to_string(state.join("incidents.tsv")).unwrap().trim_end().ends_with("\tinbox\tok\t우편함 정상"));
    // 바뀐 것이 없으면 목록을 다시 쓰지 않는다
    let (rc, out) = run.go(&[]);
    assert_eq!((rc, out.contains("EXPORT")), (0, false), "{out}");

    // 미리 보기는 아무것도 바꾸지 않는다. 시작이 오지 않은 글이 10분 넘게 남으면 장애다
    put("k-wait.json", r#"{"v":1,"kind":"post","key":"K9","n":2,"text":"주인 없는 글"}"#);
    let (rc, out) = run.go(&["--check"]);
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("WAIT k-wait.json 시작 전"), "{out}");
    let stale = drive.join("받을 것/k-wait.json");
    assert!(Command::new("touch").args(["-t", "202601010000"]).arg(&stale).status().unwrap().success());
    let (rc, out) = run.go(&[]);
    assert_eq!(rc, 1, "{out}");
    assert!(out.contains("안 가져간 파일 1개(10분 넘음): k-wait.json"), "{out}");
    assert!(stale.exists());
}

/// `[inbox]` 가 없으면 아무것도 하지 않는다. 읽기 토큰과 쓰기 토큰이 같으면 시작하지 않는다.
#[test]
fn inbox_config() {
    let tmp = Tmp::new("inbox-conf");
    let cfg = tmp.join("engram.toml");
    fs::write(&cfg, "engram_url = \"http://127.0.0.1:9\"\n").unwrap();
    assert_eq!(Run { cfg: cfg.clone() }.go(&[]), (0, String::new()));
    let tok = tmp.join("tok");
    fs::write(&tok, "egt_x\n").unwrap();
    let t = tok.to_string_lossy();
    fs::write(
        &cfg,
        format!(
            "engram_url = \"http://127.0.0.1:9\"\n[inbox]\ndir = \"{}\"\nactor = \"a\"\ntoken_file = \"{t}\"\nread_token_file = \"{t}\"\n",
            tmp.path().display()
        ),
    )
    .unwrap();
    let (rc, out) = Run { cfg }.go(&[]);
    assert_eq!(rc, 2, "{out}");
    assert!(out.contains("같은 토큰"), "{out}");
}
