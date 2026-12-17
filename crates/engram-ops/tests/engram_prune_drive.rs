//! 임시 폴더에 만든 가짜 Drive 폴더(약 200일, 빈 날 있음)만 쓴다.
//! 실제 Drive 폴더는 안 건드린다.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, last_line};

const GAPS: [&str; 8] = ["20260420", "20260530", "20260531", "20260601", "20260602", "20260603", "20260701", "20260915"];
const EXTRA: [(&str, &str); 2] = [("20260615", "1307"), ("20260801", "0907")];
const MONTHEND_FROM: [(&str, (&str, &str)); 4] = [
    ("202604", ("20260501", "0007")),
    ("202605", ("20260529", "0007")),
    ("202606", ("20260702", "0007")),
    ("202607", ("20260801", "0007")),
];
const UNKNOWN: [&str; 6] = [
    "notes.txt",
    ".knowledge-20260501-0007.dump.age.part",
    "knowledge-20260415-0007.dump.age.bak",
    "otherdb-20260415-0007.dump.age",
    "knowledge-2026041-0007.dump.age",
    "conf-20260415.sql.age",
];
const KINDS: [&str; 5] = ["dump", "manifest", "conf", "globals", "docs"];

fn dates() -> Vec<String> {
    (0..200).map(|i| Dt::date(2026, 10, 28).days(-i).fmt("%Y%m%d")).filter(|d| !GAPS.contains(&d.as_str())).collect()
}

fn recent() -> Vec<String> {
    dates().into_iter().filter(|d| d.as_str() >= "20260830").collect()
}

fn old() -> Vec<String> {
    dates().into_iter().filter(|d| d.as_str() < "20260830").collect()
}

fn name(d: &str, hm: &str, k: &str) -> String {
    match k {
        "dump" => format!("knowledge-{d}-{hm}.dump.age"),
        "manifest" => format!("knowledge-{d}-{hm}.manifest.json.age"),
        "conf" => format!("conf-{d}.tar.age"),
        "docs" => format!("docs-{d}.tar.age"),
        _ => format!("globals-{d}.sql.age"),
    }
}

fn names(d: &str) -> Vec<String> {
    KINDS.iter().map(|k| name(d, "0007", k)).collect()
}

fn monthend(ym: &str, k: &str) -> String {
    match k {
        "dump" => format!("knowledge-{ym}-monthend.dump.age"),
        "manifest" => format!("knowledge-{ym}-monthend.manifest.json.age"),
        "conf" => format!("conf-{ym}-monthend.tar.age"),
        "docs" => format!("docs-{ym}-monthend.tar.age"),
        _ => format!("globals-{ym}-monthend.sql.age"),
    }
}

fn content(name: &str) -> Vec<u8> {
    [b"age-encryption.org/v1\n-> X25519 fake\n".as_slice(), name.as_bytes()].concat()
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Snap {
    Link(PathBuf),
    Dir(Vec<String>),
    File(Vec<u8>),
}

type Snapshot = BTreeMap<String, Snap>;

fn file(name: &str) -> Option<Snap> {
    Some(Snap::File(content(name)))
}

struct World {
    root: Tmp,
    home: PathBuf,
}

impl World {
    fn build(&self, case: &str) -> PathBuf {
        let drive = self.root.join(case).join("drive");
        fs::create_dir_all(&drive).unwrap();
        for d in dates() {
            for n in names(&d) {
                fs::write(drive.join(&n), content(&n)).unwrap();
            }
        }
        for (d, hm) in EXTRA {
            for k in ["dump", "manifest"] {
                fs::write(drive.join(name(d, hm, k)), content(&name(d, hm, k))).unwrap();
            }
        }
        for n in UNKNOWN {
            fs::write(drive.join(n), [b"unknown ".as_slice(), n.as_bytes()].concat()).unwrap();
        }
        fs::create_dir(drive.join("old")).unwrap();
        fs::write(drive.join("old").join(name("20260410", "0007", "dump")), b"inside a subfolder").unwrap();
        fs::write(self.root.join(case).join("outside.dump.age"), b"outside").unwrap();
        std::os::unix::fs::symlink("../outside.dump.age", drive.join(name("20260420", "0007", "dump"))).unwrap();
        drive
    }

    fn small(&self, case: &str, old_dates: &[&str]) -> PathBuf {
        let drive = self.root.join(case).join("drive");
        fs::create_dir_all(&drive).unwrap();
        let mut all: Vec<String> = old_dates.iter().map(|d| d.to_string()).collect();
        all.extend(recent().into_iter().take(14));
        for d in all {
            for n in names(&d) {
                fs::write(drive.join(&n), content(&n)).unwrap();
            }
        }
        drive
    }

    fn run(&self, drive: &Path, args: &[&str], today: &str) -> (i32, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_engram-prune"))
            .arg("--drive")
            .arg(drive)
            .args(["--today", today])
            .args(args)
            .env("HOME", &self.home)
            .output()
            .unwrap();
        let (out, err) = (String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned());
        let rc = o.status.code().unwrap_or(-1);
        let last = if out.trim().is_empty() {
            let e = err.trim();
            e.chars().skip(e.chars().count().saturating_sub(200)).collect()
        } else {
            last_line(&out).to_owned()
        };
        let case = drive.parent().unwrap().file_name().unwrap().to_string_lossy();
        println!("  $ engram-prune --drive tmp/{case} {} → rc={rc} | {last}", args.join(" "));
        (rc, out)
    }
}

fn snapshot(drive: &Path) -> Snapshot {
    let mut snap = Snapshot::new();
    for e in fs::read_dir(drive).unwrap().flatten() {
        let (n, p, ty) = (e.file_name().to_string_lossy().into_owned(), e.path(), e.file_type().unwrap());
        let s = if ty.is_symlink() {
            Snap::Link(fs::read_link(&p).unwrap())
        } else if ty.is_dir() {
            let mut v: Vec<String> = fs::read_dir(&p).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            Snap::Dir(v)
        } else {
            Snap::File(fs::read(&p).unwrap())
        };
        snap.insert(n, s);
    }
    snap
}

fn lines<'a>(out: &'a str, verb: &str) -> Vec<&'a str> {
    let head = format!("DRIVE PRUNE {verb} ");
    out.lines().filter(|l| l.starts_with(&head)).collect()
}

/// 공백으로 세 번 자른 뒤의 나머지(넷째 칸부터 끝까지).
fn rest(l: &str) -> String {
    l.splitn(4, ' ').nth(3).unwrap_or("").to_owned()
}

fn is_old_dated(name: &str) -> bool {
    old().iter().any(|d| name.contains(&format!("-{d}-")) || name.contains(&format!("-{d}.")))
}

fn is_file(s: Option<&Snap>) -> bool {
    matches!(s, Some(Snap::File(_)))
}

fn sources() -> BTreeSet<String> {
    MONTHEND_FROM.iter().flat_map(|(_, (d, hm))| KINDS.iter().map(move |k| name(d, hm, k))).collect()
}

#[test]
fn engram_prune_drive() {
    let root = Tmp::new("prune-drive-test");
    let w = World { home: root.join("home"), root };
    fs::create_dir_all(&w.home).unwrap();
    let mut t = Checks::new("test_engram_prune_drive");
    let today = "20261028";
    let (recent, unknown) = (recent(), UNKNOWN.map(str::to_owned));

    let orig = snapshot(&w.build("orig"));
    let clean = w.build("clean");
    let (rc0, out0) = w.run(&clean, &["--apply"], today);
    let after = snapshot(&clean);

    // test_last_60_days_kept
    let kept = recent.iter().all(|d| names(d).iter().all(|n| after.get(n) == orig.get(n)));
    t.check_d(
        "test_last_60_days_kept 오늘 포함 60개 날짜(0830~1028) 세트는 이름·내용 그대로, 60일째(0829)는 지움",
        rc0 == 0
            && recent.len() == 59
            && kept
            && after.contains_key(&name("20260830", "0007", "dump"))
            && !after.contains_key(&name("20260829", "0007", "dump")),
        format!("rc={rc0}"),
    );

    // test_month_end_from_next_month_first_day
    let ok = MONTHEND_FROM
        .iter()
        .filter(|(ym, _)| ["202604", "202606", "202607"].contains(ym))
        .all(|(ym, (d, hm))| KINDS.iter().all(|k| after.get(&monthend(ym, k)) == orig.get(&name(d, hm, k))));
    t.check(
        "test_month_end_from_next_month_first_day 4월 ← 0501, 6월 ← 0702(1일 없음, 3일 안), 7월 ← 0801 의 이른 쌍(00:07, 09:07 아님)",
        ok && after.get(&monthend("202607", "dump")) != orig.get(&name("20260801", "0907", "dump")),
    );

    // test_month_end_fallback_latest_in_month
    let ok = KINDS.iter().all(|k| after.get(&monthend("202605", k)) == orig.get(&name("20260529", "0007", k)));
    t.check("test_month_end_fallback_latest_in_month 6월 1~3일이 없으면 5월 월말본은 5월의 마지막 세트 0529", ok);
    let drive = w.small("two-roles", &["20260210", "20260302"]);
    let (rc, _) = w.run(&drive, &["--apply"], today);
    let left = snapshot(&drive);
    t.check_d(
        "test_month_end_fallback_latest_in_month 한 세트는 한 달의 월말본만: 0302 → 2026-02 월말본, 3월 월말본은 없음, 0210 은 지움",
        rc == 0
            && left.get(&monthend("202602", "dump")).cloned() == file(&name("20260302", "0007", "dump"))
            && !left.keys().any(|n| n.contains("202603-monthend"))
            && !left.contains_key(&name("20260210", "0007", "dump")),
        format!("rc={rc}"),
    );
    let drive = w.small("year-end", &["20251130", "20251215", "20251231", "20260101", "20260115"]);
    let (rc, _) = w.run(&drive, &["--apply"], today);
    let left = snapshot(&drive);
    t.check_d(
        "test_month_end_from_next_month_first_day 해 넘김: 2025-12 월말본 ← 20260101(1231 아님), 2025-11 ← 1130, 2026-01 ← 0115, 1215·1231 은 지움",
        rc == 0
            && left.get(&monthend("202512", "dump")).cloned() == file(&name("20260101", "0007", "dump"))
            && left.get(&monthend("202511", "dump")).cloned() == file(&name("20251130", "0007", "dump"))
            && left.get(&monthend("202601", "dump")).cloned() == file(&name("20260115", "0007", "dump"))
            && !left.contains_key(&name("20251215", "0007", "dump"))
            && !left.contains_key(&name("20251231", "0007", "dump")),
        format!("rc={rc}"),
    );

    // test_rename_scheme_and_manifest_kept
    let got: BTreeSet<String> = after.keys().filter(|n| n.contains("monthend")).cloned().collect();
    let want: BTreeSet<String> = MONTHEND_FROM.iter().flat_map(|(ym, _)| KINDS.iter().map(move |k| monthend(ym, k))).collect();
    let sources_gone = sources().iter().all(|n| !after.contains_key(n));
    let manifest = after.get(&monthend("202604", "manifest")).cloned();
    let logged =
        out0.contains("DRIVE PRUNE RENAME knowledge-20260501-0007.manifest.json.age -> knowledge-202604-monthend.manifest.json.age");
    t.check_d(
        "test_rename_scheme_and_manifest_kept 월말본 이름은 <종류>-YYYYMM-monthend.<확장자>.age 16개뿐, 원래 이름은 없어지고 매니페스트 내용(원래 시각)은 그대로",
        got == want && sources_gone && manifest == file("knowledge-20260501-0007.manifest.json.age") && logged,
        format!("extra={:?} missing={:?}", got.difference(&want).collect::<Vec<_>>(), want.difference(&got).collect::<Vec<_>>()),
    );

    // test_other_old_sets_deleted
    let left: Vec<&String> = after.keys().filter(|n| is_old_dated(n) && !unknown.contains(n) && is_file(after.get(*n))).collect();
    let old_files: BTreeSet<String> =
        orig.keys().filter(|n| is_old_dated(n) && !unknown.contains(n) && is_file(orig.get(*n))).cloned().collect();
    let deleted: BTreeSet<String> = lines(&out0, "DELETE").into_iter().map(rest).collect();
    t.check_d(
        "test_other_old_sets_deleted 60일 밖 날짜 세트는 월말본으로 옮긴 것 말고 다 지움(덧붙은 쌍 0615-1307·0801-0907 포함), 지운 이름을 다 기록",
        left.is_empty()
            && deleted == old_files.difference(&sources()).cloned().collect()
            && deleted.contains(&name("20260615", "1307", "dump"))
            && deleted.contains(&name("20260801", "0907", "manifest")),
        format!("left={:?} deleted={}", left.iter().take(4).collect::<Vec<_>>(), deleted.len()),
    );

    // test_unknown_files_untouched
    let mut odd: Vec<String> = unknown.to_vec();
    odd.extend(["old".to_owned(), name("20260420", "0007", "dump")]);
    let reported: BTreeSet<String> = lines(&out0, "UNTOUCHED").into_iter().map(rest).collect();
    t.check_d(
        "test_unknown_files_untouched 모르는 이름·하위 폴더·링크는 그대로 두고 UNTOUCHED 로 보고",
        odd.iter().all(|n| after.get(n) == orig.get(n)) && reported == odd.iter().cloned().collect(),
        format!("reported={reported:?}"),
    );

    // test_refuses_when_folder_looks_wrong
    let refused = |t: &mut Checks, case: &str, mutate: &dyn Fn(&Path), expect: &str, today: &str| {
        let drive = w.build(case);
        mutate(&drive);
        let before = snapshot(&drive);
        let (rc, out) = w.run(&drive, &["--apply"], today);
        let ok = rc == 2
            && snapshot(&drive) == before
            && lines(&out, "REFUSE").iter().any(|l| l.contains(expect))
            && lines(&out, "RENAME").is_empty()
            && lines(&out, "DELETE").is_empty();
        t.check_d(format!("test_refuses_when_folder_looks_wrong {case} → rc 2, 아무것도 안 바꿈"), ok, format!("rc={rc}"));
    };
    let thin = |drive: &Path| {
        for d in recent.iter().filter(|d| d.as_str() >= "20261015").skip(6) {
            for n in names(d) {
                fs::remove_file(drive.join(n)).unwrap();
            }
        }
    };
    refused(&mut t, "r1-최근14일-6세트", &thin, "14일", today);
    refused(&mut t, "r2-dump-없는-세트", &|d| fs::remove_file(d.join(name("20260610", "0007", "dump"))).unwrap(), "20260610", today);
    refused(
        &mut t,
        "r2-manifest-만-있는-쌍",
        &|d| fs::remove_file(d.join(name("20260615", "1307", "dump"))).unwrap(),
        "20260615-1307",
        today,
    );
    refused(
        &mut t,
        "r3-날짜-못-읽음",
        &|d| fs::write(d.join("globals-20260631.sql.age"), content("x")).unwrap(),
        "globals-20260631.sql.age",
        today,
    );
    refused(
        &mut t,
        "r3-월말본-날짜-못-읽음",
        &|d| fs::write(d.join("conf-202613-monthend.tar.age"), content("x")).unwrap(),
        "conf-202613-monthend.tar.age",
        today,
    );
    refused(
        &mut t,
        "r5-월말본-이름-자리에-폴더",
        &|d| fs::create_dir(d.join(monthend("202604", "conf"))).unwrap(),
        "conf-202604-monthend.tar.age",
        today,
    );
    let drive = w.build("r5-dry-run");
    fs::create_dir(drive.join(monthend("202604", "conf"))).unwrap();
    let (rc, out) = w.run(&drive, &[], today);
    t.check_d(
        "test_refuses_when_folder_looks_wrong r5 dry-run 도 같은 거부(dry-run 이 apply 결과를 속이지 않음)",
        rc == 2 && !lines(&out, "REFUSE").is_empty(),
        format!("rc={rc}"),
    );
    refused(&mut t, "r4-오늘보다-뒤-today", &|_| (), "today", &Dt::today_local().days(2).fmt("%Y%m%d"));

    // test_idempotent_second_run
    let (rc, out) = w.run(&clean, &["--apply"], today);
    t.check_d(
        "test_idempotent_second_run 두 번째 --apply 는 바꾸는 것 없음(월말본도 안 지움), rc 0",
        rc == 0 && snapshot(&clean) == after && lines(&out, "RENAME").is_empty() && lines(&out, "DELETE").is_empty(),
        format!("rc={rc}"),
    );
    let mut left: BTreeSet<String> = orig.keys().filter(|n| is_file(orig.get(*n)) && !unknown.contains(n)).cloned().collect();
    let mut safe = true;
    for l in out0.lines().filter(|l| l.starts_with("DRIVE PRUNE RENAME ") || l.starts_with("DRIVE PRUNE DELETE ")) {
        let n = l.split(' ').nth(3).unwrap();
        left.remove(n);
        let d: String = n.split('-').nth(1).unwrap().chars().take(8).collect();
        let day: Vec<&String> = left.iter().filter(|x| x.contains(&format!("-{d}-")) || x.contains(&format!("-{d}."))).collect();
        safe &= day.is_empty() || day.iter().any(|x| x.ends_with(".dump.age"));
        safe &= day.iter().filter(|x| x.contains(".manifest.json.")).all(|x| left.contains(&x.replace(".manifest.json.", ".dump.")));
    }
    t.check("test_idempotent_second_run 어느 단계에서 끊겨도 dump 없는 쌍·세트가 안 남음(dump 를 맨 끝에)", safe);
    let drive = w.build("crash");
    for k in ["conf", "globals", "manifest"] {
        fs::rename(drive.join(name("20260501", "0007", k)), drive.join(monthend("202604", k))).unwrap();
    }
    fs::remove_file(drive.join(name("20260413", "0007", "manifest"))).unwrap();
    let (rc, _) = w.run(&drive, &["--apply"], today);
    t.check_d(
        "test_idempotent_second_run 중간에 끊긴 실행 뒤에도 같은 끝 상태로 모임",
        rc == 0 && snapshot(&drive) == after,
        format!("rc={rc}"),
    );

    // test_dry_run_changes_nothing
    let drive = w.build("dry");
    let (rc, out) = w.run(&drive, &[], today);
    let plan = lines(&out, "PLAN");
    t.check_d(
        "test_dry_run_changes_nothing --apply 없으면 안 바꾸고 계획(수·이름)만, 끝 줄 DRY-RUN",
        rc == 0
            && snapshot(&drive) == orig
            && plan.first().is_some_and(|p| p.contains("mode=dry-run") && p.contains("delete_files="))
            && lines(&out, "RENAME").len() == MONTHEND_FROM.len() * KINDS.len()
            && lines(&out, "DELETE").len() == lines(&out0, "DELETE").len()
            && last_line(&out).starts_with("DRIVE PRUNE DRY-RUN"),
        format!("rc={rc}"),
    );
}
