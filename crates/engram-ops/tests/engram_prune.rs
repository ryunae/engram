//! 임시 폴더의 가짜 .age 파일만 쓴다. 실제 backups 는 안 건드린다.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, json, last_line};
use sha2::{Digest, Sha256};

type Key = (String, String, u32);

fn stem(k: &Key) -> String {
    format!("knowledge-{}-{}", k.0, k.1) + &if k.2 > 1 { format!("-{}", k.2) } else { String::new() }
}

fn key(dt: Dt, n: u32) -> Key {
    (dt.fmt("%Y%m%d"), dt.fmt("%H%M"), n)
}

fn base() -> Dt {
    Dt::new(2026, 10, 26, 23, 7)
}

fn hourly(n: i64) -> Vec<Key> {
    (0..n).map(|i| key(base().hours(-i), 1)).collect()
}

fn urandom(n: usize) -> Vec<u8> {
    let mut b = vec![0; n];
    fs::File::open("/dev/urandom").unwrap().read_exact(&mut b).unwrap();
    b
}

fn append(p: &Path, text: &[u8]) {
    fs::OpenOptions::new().append(true).open(p).unwrap().write_all(text).unwrap();
}

/// `pathlib.glob` 의 `?` 하나만 쓰는 모양. 이름이 같은 길이이고 `?` 아닌 글자가 같다.
fn glob(dir: &Path, pat: &str) -> Vec<PathBuf> {
    let pat: Vec<char> = pat.chars().collect();
    let star = pat.last() == Some(&'*');
    let mut out: Vec<PathBuf> = fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    out.retain(|p| {
        let name: Vec<char> = p.file_name().unwrap().to_string_lossy().chars().collect();
        let fixed = if star { &pat[..pat.len() - 1] } else { &pat[..] };
        (if star { name.len() >= fixed.len() } else { name.len() == fixed.len() })
            && fixed.iter().zip(&name).all(|(a, b)| *a == '?' || a == b)
    });
    out.sort();
    out
}

fn text_of(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| fs::read_to_string(p).unwrap()).collect()
}

struct Case {
    bin: PathBuf,
    home: PathBuf,
    dir: PathBuf,
    b: PathBuf,
    state: PathBuf,
    logs: PathBuf,
    keys: Vec<Key>,
    newest_dump: PathBuf,
    dump_log: PathBuf,
}

impl Case {
    fn new(root: &Tmp, name: &str, keys: Vec<Key>, approved: bool) -> Case {
        let dir = root.join(name);
        let (b, state, logs) = (dir.join("backups"), dir.join("state"), dir.join("logs"));
        for d in [&b, &state, &logs] {
            fs::create_dir_all(d).unwrap();
        }
        for k in &keys {
            for kind in ["dump", "manifest.json"] {
                let mut body = b"age-encryption.org/v1\n-> X25519 fake\n".to_vec();
                body.extend(urandom(64));
                body.extend(stem(k).as_bytes());
                fs::write(b.join(format!("{}.{kind}.age", stem(k))), body).unwrap();
            }
        }
        let newest = keys.iter().max().unwrap();
        let d = b.join(format!("{}.dump.age", stem(newest)));
        let bytes = fs::read(&d).unwrap();
        let state_json = json!({"db": "knowledge", "dump_file": d.file_name().unwrap().to_string_lossy(),
            "dump_age_bytes": bytes.len(), "dump_age_sha256": format!("{:x}", Sha256::digest(&bytes))});
        fs::write(state.join("last-dump-knowledge.json"), state_json.to_string()).unwrap();
        let dump_log = logs.join("engram-dump.log");
        let dn = d.file_name().unwrap().to_string_lossy().into_owned();
        fs::write(
            &dump_log,
            format!(
                "2026-10-26 22:07:00 KST db=knowledge START\n2026-10-26 22:07:00 KST db=knowledge OK dump=old.dump.age plain_bytes=1\n\
                 2026-10-26 23:07:00 KST db=knowledge START\n2026-10-26 23:07:01 KST db=knowledge OK dump={dn} plain_bytes=1 age_bytes=1\n\
                 2026-10-26 23:07:01 KST db=knowledge DRIVE SKIP 오늘 복사본 있음\n"
            ),
        )
        .unwrap();
        let c = Case {
            bin: env!("CARGO_BIN_EXE_engram-prune").into(),
            home: root.join("home"),
            dir,
            b,
            state,
            logs,
            keys,
            newest_dump: d,
            dump_log,
        };
        fs::create_dir_all(&c.home).unwrap();
        c.restore(true, 1);
        if approved {
            // 가짜 state 에서만 만드는 승인 표식(실제 state 엔 안 만듦)
            fs::write(c.state.join("prune-first-approved"), "test\n").unwrap();
        }
        c
    }

    fn restore(&self, ok: bool, hours_ago: i64) {
        let t = Dt::now_kst().hours(-hours_ago).fmt("%Y-%m-%dT%H:%M:%S+09:00");
        fs::write(self.state.join("last-restore-check.json"), json!({"ok": ok, "finished_at_kst": t}).to_string()).unwrap();
    }

    fn run_in(&self, args: &[&str], bdir: Option<&Path>) -> (i32, String) {
        let o = Command::new(&self.bin)
            .arg("--backups-dir")
            .arg(bdir.unwrap_or(&self.b))
            .arg("--state-dir")
            .arg(&self.state)
            .arg("--dump-log")
            .arg(&self.dump_log)
            .arg("--log-dir")
            .arg(&self.logs)
            .args(args)
            .env("HOME", &self.home)
            .output()
            .unwrap();
        let (out, err) = (String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned());
        let rc = o.status.code().unwrap_or(-1);
        let tail = if out.trim().is_empty() { err.trim().chars().take(200).collect() } else { last_line(&out).to_owned() };
        println!("  $ engram-prune {}  ({}) → rc={rc} | {tail}", args.join(" "), self.dir.file_name().unwrap().to_string_lossy());
        (rc, out)
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        self.run_in(args, None)
    }

    fn sf(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.state.join(name)).ok()
    }

    fn files(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(&self.b).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    fn pairs_left(&self) -> BTreeSet<Key> {
        self.keys
            .iter()
            .filter(|k| {
                self.b.join(format!("{}.dump.age", stem(k))).exists() && self.b.join(format!("{}.manifest.json.age", stem(k))).exists()
            })
            .cloned()
            .collect()
    }

    fn apply_until_done(&self) -> Vec<(i32, i64)> {
        let mut runs = Vec::new();
        for _ in 0..10 {
            let before = self.files().len() as i64;
            let (rc, out) = self.run(&["--apply"]);
            runs.push((rc, before - self.files().len() as i64));
            if rc != 0 || out.contains("지울 것 없음") {
                break;
            }
        }
        runs
    }

    fn prune_files(&self) -> Vec<String> {
        fs::read_dir(&self.state)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("PRUNE-"))
            .collect()
    }
}

fn deleted_count(out: &str) -> usize {
    out.lines().filter(|l| l.contains(" 삭제 knowledge-")).count()
}

fn set(keys: &[Key]) -> BTreeSet<Key> {
    keys.iter().cloned().collect()
}

#[test]
fn engram_prune() {
    let root = Tmp::new("prune-test");
    let mut t = Checks::new("test_engram_prune");
    let k = |d: Dt| key(d, 1);

    // T1~T3
    for (n, name) in [(10, "T1 48개 이하(10쌍)"), (48, "T2 정확히 48쌍"), (49, "T3 49쌍(49번째는 그날 대표라 남음)")] {
        let c = Case::new(&root, &format!("t{n}"), hourly(n), true);
        let before = c.files();
        let (rc, out) = c.run(&["--apply"]);
        t.check(format!("{name} → 지울 것 없음, rc 0"), rc == 0 && out.contains("지울 것 없음") && c.files() == before);
    }

    // T4 60쌍: 한도·dry-run·다음 실행
    let c = Case::new(&root, "t60", hourly(60), true);
    let before = c.files();
    let (rc, out) = c.run(&[]);
    t.check(
        "T4a dry-run 기본: 아무것도 안 지움, [dry-run] 표시, 삭제 6 + 한도로 남김 5",
        rc == 0
            && c.files() == before
            && deleted_count(&out) == 6
            && out.matches("다음 실행으로 남김(한도)").count() == 5
            && out.lines().all(|l| l.contains("[dry-run]")),
    );
    let runs = c.apply_until_done();
    let old12: Vec<Key> = hourly(60)[48..].to_vec();
    let keep_rep = old12[0].clone();
    let mut want = set(&hourly(48));
    want.insert(keep_rep);
    t.check_d(
        "T4b 60쌍 → 시간별 48 + 그날 대표 1 남김, 11쌍을 6·5 로 나눠 지움(한 번에 12파일 이하)",
        runs == [(0, 12), (0, 10), (0, 0)] && c.pairs_left() == want,
        format!("{runs:?}"),
    );
    let logs = glob(&c.logs, "prune-*");
    let logs: Vec<PathBuf> = logs.into_iter().filter(|p| p.extension().is_some_and(|e| e == "log")).collect();
    let txt = text_of(&logs);
    let lens = ["prune-20261026-2200.log".len(), "prune-20261026.log".len()];
    t.check(
        "T4c 기록 파일 prune-YYYYMMDD-HHMM.log(조용한 실행은 prune-YYYYMMDD.log) 에 쌍 이름·bytes·사유, dry-run 은 [dry-run] 표시",
        !logs.is_empty()
            && logs.iter().all(|p| lens.contains(&p.file_name().unwrap().to_string_lossy().chars().count()))
            && txt.contains(&format!("삭제 {} bytes=", stem(old12.last().unwrap())))
            && txt.contains("사유=시간별 48쌍 밖")
            && txt.contains("[dry-run] 삭제")
            && txt.contains("KST 삭제 knowledge-"),
    );
    let first: Vec<String> = txt
        .lines()
        .filter(|l| l.contains(" 삭제 knowledge-") && !l.contains("[dry-run]"))
        .map(|l| l.split(" 삭제 ").nth(1).unwrap().split_whitespace().next().unwrap().to_owned())
        .take(6)
        .collect();
    let mut sorted = old12.clone();
    sorted.sort();
    let want_first: Vec<String> = sorted[..6].iter().map(stem).collect();
    t.check_d("T4d 오래된 것부터 지움", first == want_first, first.join(" "));

    // T5 14일 초과
    let days: Vec<Dt> = (0..20).map(|i| Dt::date(2026, 10, 4).days(i)).collect(); // 10-04 ~ 10-23
    let at = |d: &Dt, h: i64| k(Dt(d.0 + h * 3600 + 7 * 60));
    let olds: Vec<Key> = days.iter().map(|d| at(d, 1)).chain(days.iter().map(|d| at(d, 22))).collect();
    let mut keys = hourly(48);
    keys.extend(olds.clone());
    let c = Case::new(&root, "t-days", keys, true);
    let runs = c.apply_until_done();
    let mut want = set(&hourly(48));
    want.extend(days[days.len() - 14..].iter().map(|d| at(d, 22)));
    t.check_d(
        "T5 날짜 14일 초과: 최근 14일은 그날 가장 늦은 쌍만, 그 전 날짜는 다 지움(26쌍 → 6·6·6·6·2)",
        c.pairs_left() == want && runs.iter().map(|r| r.1).collect::<Vec<_>>() == [12, 12, 12, 12, 4, 0] && runs.iter().all(|r| r.0 == 0),
        format!("{runs:?}"),
    );

    // T6 짝 없음 + T7 접미사 + T8 이상한 이름
    let s = |a: &str, b: &str, n: u32| (a.to_owned(), b.to_owned(), n);
    let mut keys = hourly(47);
    keys.extend([key(base(), 2), s("20261020", "1829", 1), s("20261020", "1829", 2), s("20261020", "1829", 3)]);
    let c = Case::new(&root, "t-mix", keys, true);
    fs::write(c.b.join("knowledge-20261001-0107.dump.age"), b"age-encryption.org/v1\norphan").unwrap();
    fs::write(c.b.join("knowledge-20261002-0107.manifest.json.age"), b"age-encryption.org/v1\norphan").unwrap();
    let outside = c.dir.join("outside.dump.age");
    fs::write(&outside, b"outside").unwrap();
    let odd = [
        "conf-20261026.tar.age",
        "globals-20261026.sql.age",
        "knowledge-2026102-1829.dump.age",
        "knowledge-20261399-0000.dump.age",
        "knowledge-20261399-0000.manifest.json.age",
        "knowledge-20261001-0107.dump.age.bak",
        "knowledge-20261001-0107-1.dump.age",
        "knowledge-20261001-0107-1.manifest.json.age",
        "age-recipient.pub",
        "Knowledge-20261003-0107.dump.age", // 맥은 대소문자 무시 FS 라 다른 파일과 겹치지 않는 이름
    ];
    for n in odd {
        fs::write(c.b.join(n), b"x").unwrap();
    }
    fs::create_dir(c.b.join("knowledge-20261001-0207.dump.age")).unwrap();
    fs::write(c.b.join("knowledge-20261001-0207.manifest.json.age"), b"x").unwrap();
    for kind in ["dump", "manifest.json"] {
        std::os::unix::fs::symlink(&outside, c.b.join(format!("knowledge-20261001-0307.{kind}.age"))).unwrap();
    }
    let runs = c.apply_until_done();
    let left: BTreeSet<String> = c.files().into_iter().collect();
    let txt = text_of(&glob(&c.logs, "prune-*").into_iter().filter(|p| p.extension().is_some_and(|e| e == "log")).collect::<Vec<_>>());
    t.check(
        "T6 짝 없음(한쪽만) 은 안 지우고 '짝 없음' 보고",
        left.contains("knowledge-20261001-0107.dump.age")
            && left.contains("knowledge-20261002-0107.manifest.json.age")
            && txt.contains("짝 없음 knowledge-20261001-0107 (dump만)")
            && txt.contains("짝 없음 knowledge-20261002-0107 (manifest만)"),
    );
    let mut want = set(&hourly(47));
    want.extend([key(base(), 2), s("20261020", "1829", 3)]);
    t.check_d(
        "T7 같은 시각 접미사는 별개 쌍: 최신은 -2, 옛날 1829/-2 지우고 1829-3 남김",
        c.pairs_left() == want && txt.contains("최신 쌍 knowledge-20261026-2307-2"),
        format!("{runs:?}"),
    );
    let mut kept: Vec<&str> = odd.to_vec();
    kept.extend(["knowledge-20261001-0207.dump.age", "knowledge-20261001-0307.dump.age", "knowledge-20261001-0307.manifest.json.age"]);
    t.check(
        "T8 이상한 이름·conf·globals·공개키·디렉터리·밖을 가리키는 링크는 그대로",
        kept.iter().all(|n| left.contains(*n))
            && c.b.join("knowledge-20261001-0207.dump.age").is_dir()
            && fs::read(&outside).unwrap() == b"outside"
            && txt.contains("건드리지 않음 conf-20261026.tar.age"),
    );

    // T9~T13 직전 백업 비정상 → 아무것도 안 지움, rc 2
    let bad = |t: &mut Checks, name: &str, mutate: &dyn Fn(&Case), expect: &str| {
        let c = Case::new(&root, name, hourly(60), true);
        mutate(&c);
        let before = c.files();
        let (rc, out) = c.run(&["--apply"]);
        t.check_d(format!("{name} → rc 2, 0개 지움"), rc == 2 && c.files() == before && out.contains(expect), last_line(&out));
    };
    bad(
        &mut t,
        "T9a 로그 마지막 실행에 FAIL",
        &|c| append(&c.dump_log, "2026-10-26 23:07:02 KST db=knowledge FAIL rc=5\n".as_bytes()),
        "a)",
    );
    bad(
        &mut t,
        "T9b 로그 마지막이 START 뿐(도는 중/실패)",
        &|c| append(&c.dump_log, "2026-10-27 00:07:00 KST db=knowledge START\n".as_bytes()),
        "a)",
    );
    let c = Case::new(&root, "T9c", hourly(60), true);
    append(&c.dump_log, "2026-10-26 23:07:02 KST db=knowledge DRIVE PRUNE FAIL rc=2\n".as_bytes());
    let (rc, out) = c.run(&[]);
    t.check_d(
        "T9c 로그 마지막 실행의 DRIVE PRUNE FAIL(Drive 보관 정리 실패)은 덤프 실패가 아님 → 정상 통과, dry-run 삭제 6쌍, rc 0",
        rc == 0 && deleted_count(&out) == 6,
        last_line(&out),
    );
    let newest = |c: &Case| c.newest_dump.file_name().unwrap().to_string_lossy().into_owned();
    bad(
        &mut t,
        "T9d 로그 마지막 실행의 FAIL 줄 안 U+2028 뒤 START·OK 조각은 줄 안 글자",
        &|c| {
            append(
                &c.dump_log,
                format!(
                    "2026-10-26 23:07:02 KST db=knowledge FAIL rc=5 가\u{2028} db=knowledge START\u{2028} db=knowledge OK dump={} x\n",
                    newest(c)
                )
                .as_bytes(),
            )
        },
        "a)",
    );
    bad(
        &mut t,
        "T9e 로그 마지막 실행의 FAIL 줄 안 \\r 뒤 START·OK 조각은 줄 안 글자",
        &|c| {
            append(
                &c.dump_log,
                format!("2026-10-26 23:07:02 KST db=knowledge FAIL rc=5 가\r db=knowledge START\r db=knowledge OK dump={} x\n", newest(c))
                    .as_bytes(),
            )
        },
        "a)",
    );
    let c = Case::new(&root, "T9f", hourly(60), true);
    let n = newest(&c);
    fs::write(&c.dump_log, format!("2026-10-26 23:07:00 KST db=knowledge START\r\n2026-10-26 23:07:01 KST db=knowledge OK dump={n}\r\n"))
        .unwrap();
    let (rc, out) = c.run(&[]);
    t.check_d(
        "T9f CRLF 로그는 줄 끝 \\r 하나를 떼고 읽는다 → 정상 통과, dry-run 삭제 6쌍, rc 0",
        rc == 0 && deleted_count(&out) == 6,
        last_line(&out),
    );
    bad(
        &mut t,
        "T10a 최신 쌍 SHA 불일치",
        &|c| {
            let p = c.state.join("last-dump-knowledge.json");
            let mut j: engram_testkit::Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
            j["dump_age_sha256"] = json!("0".repeat(64));
            fs::write(&p, j.to_string()).unwrap();
        },
        "SHA256",
    );
    bad(&mut t, "T10b 최신 쌍 크기 불일치(파일이 바뀜)", &|c| append(&c.newest_dump, b"tamper"), "크기");
    bad(
        &mut t,
        "T11 최신 manifest age 머리글 이상",
        &|c| fs::write(c.newest_dump.with_file_name(newest(c).replace(".dump.", ".manifest.json.")), b"PLAINTEXT").unwrap(),
        "c)",
    );
    bad(&mut t, "T12a 복원 점검 ok=false", &|c| c.restore(false, 1), "d)");
    bad(&mut t, "T12b 복원 점검이 49시간 전", &|c| c.restore(true, 49), "d)");
    bad(&mut t, "T12c 복원 점검이 37시간 전(36시간 기준 넘음)", &|c| c.restore(true, 37), "d)");
    let c = Case::new(&root, "T12d", hourly(60), true);
    c.restore(true, 35);
    let (rc, out) = c.run(&[]);
    t.check_d(
        "T12d 복원 점검이 35시간 전(36시간 안) → 정상 통과, dry-run 삭제 계획 6쌍, rc 0",
        rc == 0 && deleted_count(&out) == 6,
        last_line(&out),
    );
    bad(&mut t, "T13 engram-dump 도는 중(.engram-dump.lock)", &|c| fs::create_dir(c.b.join(".engram-dump.lock")).unwrap(), "도는 중");

    // T14 경로 가드
    let c = Case::new(&root, "t-guard", hourly(60), true);
    let other = c.dir.join("notbackups");
    fs::create_dir(&other).unwrap();
    for n in c.files() {
        fs::copy(c.b.join(&n), other.join(&n)).unwrap();
    }
    let (rc1, _) = c.run_in(&["--apply"], Some(&other));
    let link = c.dir.join("lnk").join("backups");
    fs::create_dir(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&c.b, &link).unwrap();
    let (rc2, _) = c.run_in(&["--apply"], Some(&link));
    t.check(
        "T14 backups 가 아닌 폴더·링크된 backups → rc 3 즉시 멈춤, 0개 지움",
        rc1 == 3 && rc2 == 3 && fs::read_dir(&other).unwrap().count() == 120 && c.files().len() == 120,
    );

    // ---- 자동 실행 연결(D-055 wire) ----
    let c = Case::new(&root, "w-gate", hourly(60), false);
    let before = c.files();
    let (rc, _) = c.run(&["--apply"]);
    let pend = c.sf("PRUNE-PENDING");
    let runlogs = glob(&c.logs, "prune-????????-????.log");
    t.check(
        "W1 처음 삭제 대상 생김(표식 없음) → 안 지우고 PRUNE-PENDING(11쌍 목록)만, [dry-run] 기록, rc 0",
        rc == 0
            && c.files() == before
            && pend.as_deref().is_some_and(|p| p.contains("지울 쌍 11개") && p.matches("사유=").count() == 11)
            && runlogs.first().is_some_and(|p| fs::read_to_string(p).unwrap().contains("[dry-run] 삭제 knowledge-"))
            && c.sf("PRUNE-NOTICE").is_none()
            && c.sf("PRUNE-ALERT").is_none(),
    );
    let daily = c.logs.join(format!("prune-{}.log", Dt::now_kst().fmt("%Y%m%d")));
    let (rc, _) = c.run(&["--apply"]);
    let dtext = fs::read_to_string(&daily).unwrap_or_default();
    t.check(
        "W2 다시 돌아도 PENDING 안 덮어씀·안 지움, 하루 로그에 한 줄만",
        rc == 0
            && c.files() == before
            && c.sf("PRUNE-PENDING") == pend
            && daily.exists()
            && dtext.lines().count() == 1
            && dtext.contains("승인 대기"),
    );
    fs::write(c.state.join("prune-first-approved"), "ok\n").unwrap();
    let (rc, _) = c.run(&["--apply"]);
    let handled = glob(&c.state.join("handled"), "PRUNE-PENDING-*");
    t.check(
        "W3 표식 생기면 다음 실행부터 실제 삭제(6쌍), PENDING → handled/, NOTICE 기록, 한도 초과 ALERT",
        rc == 0
            && before.len() - c.files().len() == 12
            && c.sf("PRUNE-PENDING").is_none()
            && handled.len() == 1
            && Some(fs::read_to_string(&handled[0]).unwrap()) == pend
            && c.sf("PRUNE-NOTICE").unwrap_or_default().matches("지움 6쌍").count() == 1
            && c.sf("PRUNE-ALERT").unwrap_or_default().matches("key=limit").count() == 1,
    );
    let (rc, _) = c.run(&["--apply"]);
    let (rc3, out3) = c.run(&["--apply"]);
    let mut want = set(&hourly(48));
    want.insert(hourly(60)[48].clone());
    t.check(
        "W3b 이어서 5쌍 지움 → NOTICE 2건, ALERT 그대로 1건, 그다음은 지울 것 없음",
        rc == 0
            && rc3 == 0
            && out3.contains("지울 것 없음")
            && c.sf("PRUNE-NOTICE").unwrap_or_default().matches(" KST 지움 ").count() == 2
            && c.sf("PRUNE-ALERT").unwrap_or_default().matches("key=").count() == 1
            && c.pairs_left() == want,
    );

    let mut keys = hourly(48);
    keys.extend(olds.clone());
    let c = Case::new(&root, "w-limit", keys, true);
    let runs = c.apply_until_done();
    t.check_d(
        "W4 한도 초과가 4번 이어져도 PRUNE-ALERT 는 한 번(key=limit), NOTICE 는 삭제 실행마다(5건)",
        c.sf("PRUNE-ALERT").unwrap_or_default().matches("key=").count() == 1
            && c.sf("PRUNE-NOTICE").unwrap_or_default().matches(" KST 지움 ").count() == 5,
        format!("{runs:?}"),
    );

    let c = Case::new(&root, "w-health", hourly(60), true);
    c.restore(true, 49);
    let before = c.files();
    let (r1, _) = c.run(&["--apply"]);
    let (r2, _) = c.run(&["--apply"]);
    let one = c.sf("PRUNE-ALERT").unwrap_or_default();
    append(&c.dump_log, b"2026-10-26 23:07:02 KST db=knowledge FAIL rc=5\n");
    let (r3, _) = c.run(&["--apply"]);
    let all = c.sf("PRUNE-ALERT").unwrap_or_default();
    let al: Vec<&str> = all.lines().collect();
    t.check(
        "W5 정상 확인 실패 → PRUNE-ALERT 에 날짜·항목·사유, 같은 사유 반복은 한 번, 다른 항목은 새 줄, 0개 지움",
        (r1, r2, r3) == (2, 2, 2)
            && one.matches("key=").count() == 1
            && one.contains("key=health-d 항목=d 사유=정상 확인 실패: d)")
            && al.len() == 2
            && al[1].contains("key=health-a 항목=a")
            && al[0].starts_with("20")
            && c.files() == before,
    );

    let c = Case::new(&root, "w-quiet", hourly(10), true);
    let (rc, _) = c.run(&["--apply"]);
    let daily = c.logs.join(format!("prune-{}.log", Dt::now_kst().fmt("%Y%m%d")));
    t.check(
        "W6 삭제 없음 → 조용히: 하루 로그 한 줄, 실행별 로그·알림 파일 없음",
        rc == 0
            && daily.exists()
            && fs::read_to_string(&daily).unwrap().lines().count() == 1
            && glob(&c.logs, "prune-????????-????.log").is_empty()
            && c.prune_files().is_empty(),
    );

    let c = Case::new(&root, "w-dry", hourly(60), false);
    let (rc, _) = c.run(&[]);
    t.check("W7 손 dry-run(--apply 없음)은 state 파일 안 씀", rc == 0 && c.prune_files().is_empty());
    let before = c.files();
    let (rc, _) = c.run(&["--app"]);
    t.check("W7a 잘린 --app 은 적용으로 읽히지 않고 파일을 그대로 둔다", rc == 2 && c.files() == before && c.prune_files().is_empty());
    let (rc, _) = c.run(&["--ap"]);
    t.check("W7b 잘린 --ap 도 적용으로 읽히지 않는다", rc == 2 && c.files() == before);

    let c = Case::new(&root, "w-split", hourly(60), true);
    c.restore(true, 49);
    let mut kept = Vec::new();
    for text in [
        "2026-10-26 23:00 KST key=health-d 항목=d 사유=가\u{2028} key=limit\n",
        "2026-10-26 23:00 KST key=health-d 항목=d 사유=가\r key=limit\n",
        "2026-10-26 22:00 KST key=limit 항목=x 사유=나\n2026-10-26 23:00 KST key=health-d 항목=d 사유=가\r\n",
    ] {
        fs::write(c.state.join("PRUNE-ALERT"), text).unwrap();
        let (rc, _) = c.run(&["--apply"]);
        kept.push(rc == 2 && fs::read(c.state.join("PRUNE-ALERT")).unwrap() == text.as_bytes());
    }
    t.check_d(
        "W8 PRUNE-ALERT 는 \\n 으로만 줄을 나누고 끝 \\r 하나를 뗀다. U+2028 과 줄 안 \\r 은 줄 안 글자라 같은 사유를 다시 쓰지 않는다",
        kept.iter().all(|k| *k),
        format!("{kept:?}"),
    );

    // 하루치 conf·globals: 최신 14개씩만 남기고, 승인 전엔 안 지운다
    let make_daily = |c: &Case, n: u32| {
        for i in 0..n {
            for (pre, ext) in [("conf", "tar"), ("globals", "sql"), ("docs", "tar")] {
                let name = format!("{pre}-202609{:02}.{ext}.age", i + 1);
                fs::write(c.b.join(name), b"age-encryption.org/v1\nfake").unwrap();
            }
        }
    };
    let c = Case::new(&root, "x-daily-wait", hourly(10), false);
    make_daily(&c, 20);
    let before = c.files();
    let (rc, out) = c.run(&["--apply"]);
    t.check_d(
        "X1 승인 전에는 하루치 conf·globals 를 안 지우고 예정만 적는다",
        rc == 0 && c.files() == before && out.contains("[승인 대기] 삭제 예정 conf-20260901.tar.age"),
        format!("{rc} {out}"),
    );
    // 18일: 종류마다 4개씩 12파일이라 한 번 한도(LIMIT_PAIRS * 2) 안에서 다 지운다
    let c = Case::new(&root, "x-daily", hourly(10), true);
    make_daily(&c, 18);
    let (rc, out) = c.run(&["--apply"]);
    let left = c.files();
    let daily_left = |pre: &str| left.iter().filter(|n| n.starts_with(pre)).count();
    t.check_d(
        "X2 승인 뒤에는 conf·globals·docs 를 최신 14개씩만 남기고 가장 오래된 것부터 지운다",
        rc == 0
            && daily_left("conf-") == 14
            && daily_left("globals-") == 14
            && daily_left("docs-") == 14
            && !left.contains(&"conf-20260904.tar.age".to_owned())
            && left.contains(&"conf-20260905.tar.age".to_owned())
            && left.contains(&"globals-20260918.sql.age".to_owned())
            && c.pairs_left().len() == 10,
        format!("{rc} {out}"),
    );
    let (rc, out) = c.run(&["--apply"]);
    t.check_d("X3 다시 돌려도 더 안 지운다", rc == 0 && c.files() == left && !out.contains(" 삭제 conf-"), format!("{rc} {out}"));

    // 시작·끝 표식: 실행 기록은 끝에 한꺼번에 쓰므로, 상태 화면이 "안 돎"·"끝나지 않음"을 알 수 있게 따로 남긴다
    let c = Case::new(&root, "y-marks", hourly(10), true);
    let (rc, _) = c.run(&[]);
    t.check("Y1 dry-run 은 표식을 남기지 않는다", rc == 0 && c.sf("prune-last-start").is_none() && c.sf("prune-last-end").is_none());
    let (rc, _) = c.run(&["--apply"]);
    let (start, end) = (c.sf("prune-last-start").unwrap_or_default(), c.sf("prune-last-end").unwrap_or_default());
    let iso = |s: &str| {
        let w = s.split_whitespace().next().unwrap_or("");
        w.len() == 25 && w.ends_with("+09:00") && w.as_bytes()[10] == b'T'
    };
    t.check_d(
        "Y2 --apply 는 시작(pid)·끝(rc) 표식을 한 줄씩 남기고, 첫 낱말은 KST ISO 시각이다",
        rc == 0 && iso(&start) && start.contains(" pid=") && iso(&end) && end.trim_end().ends_with(" rc=0") && start.lines().count() == 1,
        format!("{start:?} {end:?}"),
    );
    let c = Case::new(&root, "y-marks-fail", hourly(60), true);
    c.restore(false, 1);
    let (rc, _) = c.run(&["--apply"]);
    let end = c.sf("prune-last-end").unwrap_or_default();
    t.check_d("Y3 정상 확인 실패로 끝나도 끝 표식에 rc 가 남는다", rc == 2 && end.trim_end().ends_with(" rc=2"), format!("{rc} {end:?}"));

    // launchd 입구 bin/engram-prune: /bin/sh 로 불려 current/engram-prune 을 exec 한다(launchd 가 바뀐 실행 파일을 바로 띄우면 막힘)
    let ops = root.join("ops");
    fs::create_dir_all(ops.join("bin")).unwrap();
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bin/engram-prune"), ops.join("bin/engram-prune")).unwrap();
    let c = Case::new(&root, "y-wrap", hourly(10), true);
    let wrap = |args: &[&str]| {
        let o = Command::new("/bin/sh").arg(ops.join("bin/engram-prune")).args(args).output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    let (rc, _, err) = wrap(&["--apply"]);
    t.check_d(
        "Y4 current/engram-prune 이 없으면 입구가 rc 1 과 한 줄 안내로 끝난다",
        rc == 1 && err.contains("실행 파일이 없습니다"),
        format!("{rc} {err}"),
    );
    fs::create_dir_all(ops.join("current")).unwrap();
    std::os::unix::fs::symlink(&c.bin, ops.join("current/engram-prune")).unwrap();
    let args = [
        "--backups-dir",
        c.b.to_str().unwrap(),
        "--state-dir",
        c.state.to_str().unwrap(),
        "--dump-log",
        c.dump_log.to_str().unwrap(),
        "--log-dir",
        c.logs.to_str().unwrap(),
        "--apply",
    ];
    let (rc, out, _) = wrap(&args);
    t.check_d(
        "Y5 입구는 인자를 그대로 넘기고 실행 파일의 rc 를 돌려준다",
        rc == 0 && out.contains("지울 것 없음") && c.sf("prune-last-end").is_some_and(|e| e.trim_end().ends_with(" rc=0")),
        format!("{rc} {out}"),
    );

    // pgroonga 로그: 설정(--config)의 psql 에 데이터 폴더를 물어 8MB 넘으면 .1 로 넘긴다. 가짜 psql 과 임시 데이터 폴더만 쓴다
    const TOP: u64 = 8 * 1024 * 1024;
    let c = Case::new(&root, "z-pgroonga", hourly(10), true);
    let (fake, data) = (c.dir.join("fake"), c.dir.join("data"));
    fs::create_dir_all(&fake).unwrap();
    fs::create_dir_all(&data).unwrap();
    let psql = fake.join("psql");
    fs::write(
        &psql,
        format!(
            "#!/bin/sh\necho \"port=$PGPORT $*\" >> '{f}/psql.log'\n[ -e '{f}/fail' ] && {{ echo 'psql: error: 가짜 실패' >&2; exit 2; }}\necho '{d}'\ncat '{f}/name'\n",
            f = fake.display(),
            d = data.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&psql, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    fs::write(fake.join("name"), "pgroonga.log\n").unwrap();
    let cfg = c.dir.join("engram.toml");
    fs::write(&cfg, format!("[db]\npg_bin = \"{}\"\nport = 54321\n", fake.display())).unwrap();
    let cfg = cfg.to_str().unwrap();
    let log = data.join("pgroonga.log");
    let len = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
    // pgroonga 처럼 붙여 쓰기로 열어 쥔 채 둔다
    let mut held = fs::OpenOptions::new().append(true).create(true).open(&log).unwrap();
    held.set_len(TOP).unwrap();
    let (rc, _) = c.run(&["--apply", "--config", cfg]);
    t.check_d("Z1 8MB 를 안 넘으면 그대로 둔다", rc == 0 && len(&log) == Some(TOP) && len(&data.join("pgroonga.log.1")).is_none(), rc);
    held.set_len(TOP + 1).unwrap();
    let (rc1, _) = c.run(&["--apply"]);
    let (rc2, _) = c.run(&["--config", cfg]);
    t.check_d(
        "Z2 --config 가 없거나 dry-run 이면 pgroonga 로그를 안 건드린다",
        rc1 == 0 && rc2 == 0 && len(&log) == Some(TOP + 1) && len(&data.join("pgroonga.log.1")).is_none(),
        format!("{rc1} {rc2}"),
    );
    let (rc, _) = c.run(&["--apply", "--config", cfg]);
    held.write_all(b"next\n").unwrap();
    t.check_d(
        "Z3 8MB 를 넘으면 .1 로 넘기고 비운다. 쥐고 있던 쪽의 다음 줄은 맨 앞부터 이어진다(구멍 없음)",
        rc == 0 && len(&data.join("pgroonga.log.1")) == Some(TOP + 1) && fs::read(&log).unwrap() == b"next\n",
        format!("{rc} {:?}", len(&log)),
    );
    let asked = fs::read_to_string(fake.join("psql.log")).unwrap();
    t.check_d(
        "Z4 psql 은 설정의 port 로 postgres DB 에 데이터 폴더와 pgroonga.log_path 를 묻는다",
        asked.lines().all(|l| {
            l.starts_with("port=54321 -X -At -d postgres ") && l.contains("show data_directory") && l.contains("pgroonga.log_path")
        }),
        &asked,
    );
    // pgroonga.log_path 를 따로 적은 설치: 상대 경로는 데이터 폴더 아래, 절대 경로는 그대로
    let other = c.dir.join("elsewhere.log");
    fs::write(fake.join("name"), format!("{}\n", other.display())).unwrap();
    fs::File::create(&other).unwrap().set_len(TOP + 1).unwrap();
    let (rc, _) = c.run(&["--apply", "--config", cfg]);
    t.check_d(
        "Z5 pgroonga.log_path 가 절대 경로면 그 파일을 넘긴다",
        rc == 0 && len(&other) == Some(0) && len(&c.dir.join("elsewhere.log.1")) == Some(TOP + 1),
        rc,
    );
    // psql 이 실패해도 정리 결과(rc)는 그대로이고 표준 오류에 한 줄만 남긴다
    fs::write(fake.join("fail"), "").unwrap();
    fs::File::create(&other).unwrap().set_len(TOP + 1).unwrap();
    let o = Command::new(&c.bin)
        .args(["--backups-dir", c.b.to_str().unwrap(), "--state-dir", c.state.to_str().unwrap()])
        .args(["--dump-log", c.dump_log.to_str().unwrap(), "--log-dir", c.logs.to_str().unwrap(), "--apply", "--config", cfg])
        .env("HOME", &c.home)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    t.check_d(
        "Z6 데이터 폴더를 못 물으면 rc 는 그대로, 표준 오류 한 줄, 파일은 그대로",
        o.status.code() == Some(0)
            && err.lines().count() == 1
            && err.contains("pgroonga 로그 자리를 못 찾음")
            && len(&other) == Some(TOP + 1),
        &err,
    );
    fs::remove_file(fake.join("fail")).unwrap();
    // 입구는 자기 옆 config/engram.toml 이 있으면 --config 로 넘긴다(launchd plist 는 그대로)
    fs::create_dir_all(ops.join("config")).unwrap();
    fs::copy(cfg, ops.join("config/engram.toml")).unwrap();
    let (rc, out, _) = wrap(&args);
    t.check_d("Z7 입구는 옆의 config/engram.toml 을 --config 로 넘긴다", rc == 0 && len(&other) == Some(0), format!("{rc} {out}"));
}
