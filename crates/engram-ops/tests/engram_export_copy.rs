//! `bin/engram-export.sh` 의 맥 밖 사본(L1, C0~C7).
//! 저장소 `bin/engram-export.sh` 를 가짜 HOME·임시 age 키·시험 DB(`rt_export_copy_*`)로만 돌린다.
//! 스크립트가 부르는 가짜 HOME 의 `engram/current/engram-export` 자리에 이 크레이트의 Rust `engram-export` 를 링크로 둔다.
//! L1 은 launchd 견본을 `plutil` 로 읽고, C6 은 Rust `engram-prune --drive` 를 임시 폴더의 가짜 Drive 에 dry-run 으로 돌린다.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;

use common::{Core, at, kst, tree};
use engram_core::pg::lit_str;
use engram_testkit::db::{TestDb, base};
use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, Value, json, last_line};

const AGE: &str = "/opt/homebrew/bin/age";
const COPY: &str = "engram-export.tar.age";
const HEADER: &[u8] = b"age-encryption.org/v1";
const MARK: &str = "지울-표식-c4d1";

fn fake_drive(drive: &Path, today: Dt) {
    fs::create_dir_all(drive).unwrap();
    for i in 0..120 {
        let d = today.days(-i).fmt("%Y%m%d");
        for n in [
            format!("knowledge-{d}-0007.dump.age"),
            format!("knowledge-{d}-0007.manifest.json.age"),
            format!("conf-{d}.tar.age"),
            format!("globals-{d}.sql.age"),
        ] {
            fs::write(drive.join(&n), [HEADER, b"\n-> X25519 fake\n", n.as_bytes()].concat()).unwrap();
        }
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn has(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

fn tail(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    c[c.len().saturating_sub(n)..].iter().collect()
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "맥 전용(/opt/homebrew/bin/age-keygen, plutil)")]
fn engram_export_copy() {
    let mut t = Checks::new("test_engram_export_copy");
    let home = Tmp::new("export-copy-test");
    fs::create_dir_all(home.join("engram/current")).unwrap();
    symlink(env!("CARGO_BIN_EXE_engram-export"), home.join("engram/current/engram-export")).unwrap();
    let link = home.join("export/now");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    let sval = |p: &Path| toml::Value::String(p.to_string_lossy().into_owned());
    let db = TestDb::migrated("export_copy");
    // HOME 을 임시 폴더로 바꿔 돌리므로 ~ 로 적힌 암호 파일 자리만 풀어 둔다(파일은 읽지 않는다)
    let pw = sval(&engram_core::expand(base().db()["password_file"].as_str().unwrap()));
    let export = toml::Value::Table(toml::Table::from_iter([("dir".to_owned(), sval(&link))]));
    let write_cfg = |name: &str, over: &[(&str, toml::Value)]| {
        let mut all = vec![
            ("db.name", toml::Value::String(db.name.clone())),
            ("db.password_file", pw.clone()),
            ("paths.state_dir", sval(&home.join("state"))),
            ("export", export.clone()),
        ];
        all.extend_from_slice(over);
        base().write(&home.join(name), &all)
    };
    let conf = write_cfg("engram.toml", &[]);
    let (key, pubf) = (home.join("age-key.txt"), home.join("age-public.txt"));
    let keygen = Command::new("/opt/homebrew/bin/age-keygen").arg("-o").arg(&key).output().unwrap();
    assert!(keygen.status.success());
    fs::write(&pubf, String::from_utf8_lossy(&keygen.stderr).split("Public key: ").nth(1).unwrap()).unwrap();
    fs::create_dir(home.join("drive")).unwrap();
    let drive = home.join("drive/engram");
    let log = home.join("engram/logs/engram-export.log");
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let tool = format!("{}/bin/engram-export.sh", engram_ops::root());
    let env = [
        ("HOME", s(home.path())),
        ("TMPDIR", s(home.path())),
        ("PATH", "/usr/bin:/bin".to_owned()),
        ("ENGRAM_CONFIG", s(&conf)),
        ("ENGRAM_AGE_PUB", s(&pubf)),
        ("ENGRAM_DRIVE_DIR", s(&drive)),
    ];
    let run = |over: &[(&str, &str)]| {
        let o = Command::new("/bin/bash")
            .arg(&tool)
            .env_clear()
            .envs(env.iter().map(|(k, v)| (*k, v.as_str())))
            .envs(over.iter().copied())
            .output()
            .unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    // 임시 비밀키로 풀어 tar 안의 `now/` 아래 {상대 경로: 바이트}. 못 풀면 None.
    // macOS `tar -x` 는 한글 이름을 NFD 로 바꿔 쓰므로 tar 에 적힌 이름 그대로 푸는 `pax -r` 를 쓴다
    let opened = |path: &Path, tag: &str| -> Option<BTreeMap<String, Vec<u8>>> {
        let out = home.join("opened").join(tag);
        fs::create_dir_all(&out).unwrap();
        let tar = out.with_extension("tar");
        let ok = Command::new(AGE).arg("-d").arg("-i").arg(&key).arg("-o").arg(&tar).arg(path).status().unwrap().success()
            && Command::new("/bin/pax").arg("-r").arg("-f").arg(&tar).current_dir(&out).output().unwrap().status.success();
        ok.then(|| tree(&out).into_iter().map(|(k, v)| (k.strip_prefix("now/").map_or(k.clone(), str::to_owned), v)).collect())
    };
    let last_log = || last_line(&fs::read_to_string(&log).unwrap_or_default()).to_owned();

    let plist = Path::new(engram_ops::root()).join("launchd/com.example.engram-export.plist");
    let lint = Command::new("/usr/bin/plutil").arg("-lint").arg(&plist).output().unwrap();
    let text = fs::read_to_string(&plist).unwrap_or_default();
    // plistlib.loads 대신 plutil 이 JSON 으로 바꾼 것을 읽는다
    let job: Value = if lint.status.success() {
        let o = Command::new("/usr/bin/plutil").args(["-convert", "json", "-o", "-"]).arg(&plist).output().unwrap();
        serde_json::from_slice(&o.stdout).unwrap()
    } else {
        json!({})
    };
    let env_keys: BTreeSet<&str> =
        job["EnvironmentVariables"].as_object().map(|m| m.keys().map(String::as_str).collect()).unwrap_or_default();
    let users: BTreeSet<&str> =
        regex::Regex::new(r"/Users/([^/<]+)").unwrap().captures_iter(&text).map(|c| c.get(1).unwrap().as_str()).collect();
    let me =
        std::env::var("HOME").ok().and_then(|h| Path::new(&h).file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
    let said = format!("{}{}", String::from_utf8_lossy(&lint.stdout), String::from_utf8_lossy(&lint.stderr));
    t.check_d(
        "L1 견본 plist 는 plutil -lint 를 지나고 매일 03:47 에 bin/engram-export.sh 를 부르며 RunAtLoad 는 거짓, 자리표시만 쓴다",
        lint.status.success()
            && job["Label"] == json!("com.example.engram-export")
            && job["ProgramArguments"].as_array().and_then(|a| a.last()) == Some(&json!("/Users/YOURNAME/engram/bin/engram-export.sh"))
            && job["StartCalendarInterval"] == json!({"Hour": 3, "Minute": 47})
            && job["RunAtLoad"] == json!(false)
            && env_keys == BTreeSet::from(["ENGRAM_AGE_PUB", "ENGRAM_DRIVE_DIR"])
            && !me.is_empty()
            && !text.contains(&me)
            && users == BTreeSet::from(["YOURNAME"])
            && !text.contains("age1"),
        tail(said.trim(), 200),
    );

    let c = Core::new(&db);
    c.capture(&json!([{"kind": "note", "title": "사본 노트 제목", "body": "사본 본문 글\n"}]), "c-note", at(&kst("2026-03-10", "12:00")))
        .unwrap();
    let gone = c
        .capture(
            &json!([{"kind": "note", "title": format!("{MARK} 메모"), "body": format!("앞 {MARK} 뒤")}]),
            "c-gone",
            at(&kst("2026-03-10", "13:00")),
        )
        .unwrap();

    let (rc, err) = run(&[("ENGRAM_DRIVE_DIR", "")]);
    t.check_d(
        "C0 ENGRAM_DRIVE_DIR 이 비면 내보내기만 하고 사본을 건너뛰며 한 줄 남긴다",
        rc == 0 && link.is_symlink() && !drive.exists() && last_log().contains("COPY SKIP"),
        format!("({rc}, {:?}, {:?})", tail(&err, 300), last_log()),
    );

    let (rc, err) = run(&[]);
    let copy = drive.join(COPY);
    let listed = names(&drive);
    let raw = fs::read(&copy).unwrap_or_default();
    t.check_d(
        "C1 임시 HOME, 임시 age 열쇠, 시험 DB 로 돌면 사본 하나가 생기고 age 머리글로 시작한다",
        rc == 0 && listed == [COPY] && raw.starts_with(HEADER) && last_log().contains("COPY OK"),
        format!("({rc}, {:?}, {listed:?}, {:?})", tail(&err, 300), last_log()),
    );
    let inside = if raw.is_empty() { None } else { opened(&copy, "c2") };
    t.check_d(
        "C2 임시 비밀키로 풀면 dir 이 가리키던 폴더와 같은 파일 목록과 내용이다",
        inside.as_ref().is_some_and(|m| *m == tree(&link) && m.len() == 2),
        format!("{:?}", inside.as_ref().map(|m| m.keys().collect::<Vec<_>>())),
    );
    t.check(
        "C3 사본 파일을 바이트로 훑어도 시험 노트의 제목과 본문 글이 보이지 않는다",
        !raw.is_empty() && !["사본 노트 제목", "사본 본문 글", MARK].iter().any(|s| has(&raw, s)),
    );

    let marked_in = |m: &BTreeMap<String, Vec<u8>>| m.iter().any(|(k, v)| has(&[k.as_bytes(), v].concat(), MARK));
    let marked = inside.as_ref().is_some_and(marked_in);
    c.call(&format!(
        "select core.purge_document({}, {}, 'user', {}, {}, true)",
        lit_str(&c.host),
        c.epoch,
        gone["document_id"],
        lit_str("잘못 넣음")
    ));
    let (rc, err) = run(&[]);
    let after = if copy.exists() { opened(&copy, "c4") } else { None };
    t.check_d(
        "C4 지우기 뒤 다시 돌면 사본을 풀어도 표식 글이 없고 사본 폴더에 옛 사본이 남지 않는다",
        marked && rc == 0 && after.as_ref().is_some_and(|m| m.len() == 1 && !marked_in(m)) && names(&drive) == [COPY],
        format!("({rc}, {:?}, {:?})", tail(&err, 300), after.as_ref().map(|m| m.keys().collect::<Vec<_>>())),
    );

    let (bad_pub, bad_drive) = (home.join("bad-public.txt"), home.join("drive/bad"));
    fs::write(&bad_pub, "not-a-key\n").unwrap();
    let (r4, e4) = run(&[("ENGRAM_AGE_PUB", &s(&bad_pub)), ("ENGRAM_DRIVE_DIR", &s(&bad_drive))]);
    let (r5, e5) = run(&[("ENGRAM_DRIVE_DIR", &s(&home.join("nomount/engram")))]);
    t.check_d(
        "C5 공개키 형식이 틀리면 종료 4이고 사본 폴더에 아무 파일도 없다. 사본 폴더 부모가 없으면 종료 5다",
        r4 == 4 && names(&bad_drive).is_empty() && r5 == 5 && !home.join("nomount").exists(),
        format!("({r4}, {r5}, {:?}, {:?})", tail(&e4, 200), tail(&e5, 200)),
    );

    let today = Dt::date(2026, 10, 28);
    let (plain, with_copy) = (home.join("prune/plain"), home.join("prune/with-copy"));
    fake_drive(&plain, today);
    fake_drive(&with_copy, today);
    if copy.exists() {
        fs::copy(&copy, with_copy.join(COPY)).unwrap();
    }
    let prune = |d: &Path| {
        let o = Command::new(env!("CARGO_BIN_EXE_engram-prune"))
            .arg("--drive")
            .arg(d)
            .args(["--today", &today.fmt("%Y%m%d")])
            .env("HOME", home.path())
            .output()
            .unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let ((rc0, out0), (rc1, out1)) = (prune(&plain), prune(&with_copy));
    let plan = |out: &str| {
        let mut v: Vec<String> = out
            .split('\n')
            .filter(|x| x.starts_with("DRIVE PRUNE DELETE ") || x.starts_with("DRIVE PRUNE RENAME "))
            .map(str::to_owned)
            .collect();
        v.sort();
        v
    };
    let untouched = format!("UNTOUCHED {COPY}");
    t.check_d(
        "C6 engram-prune --drive dry-run 은 사본을 UNTOUCHED 로만 찍고 지울 것과 바꿀 것은 사본이 없을 때와 같다",
        rc0 == 0
            && rc1 == 0
            && out1.contains(&untouched)
            && !out0.contains(&untouched)
            && plan(&out0) == plan(&out1)
            && !plan(&out0).is_empty()
            && with_copy.join(COPY).exists(),
        format!("({rc0}, {rc1}, {:?})", tail(&out1, 300)),
    );

    let failed = home.join("drive/failed");
    let bad = write_cfg("bad.toml", &[("db.port", toml::Value::Integer(1))]);
    let (r7, e7) = run(&[("ENGRAM_CONFIG", &s(&bad)), ("ENGRAM_DRIVE_DIR", &s(&failed))]);
    t.check_d(
        "C7 앞 성공의 폴더가 있어도 내보내기가 실패하면 그 종료 코드 1로 끝나고 age 사본을 남기지 않는다",
        r7 == 1 && link.is_symlink() && !failed.exists() && last_log().contains("EXPORT rc=1"),
        format!("({r7}, {:?}, {:?})", tail(&e7, 300), last_log()),
    );
}
