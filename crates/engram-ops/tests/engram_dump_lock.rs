//! 저장소 `bin/engram-dump.sh` 를 가짜 HOME 에서만 돌린다.
//! 가짜 HOME 에는 age 공개키가 없어서, 잠금을 지난 덤프는 age 확인에서 rc 4 로 멈춘다(pg_dump 까지 안 감).

use std::fs::{self, File, FileTimes};
use std::process::Command;
use std::time::{Duration, SystemTime};

use engram_testkit::{Checks, Tmp};

/// 죽은 덤프가 남긴 평문 임시 파일과, 덤프 것이 아닌 복원 연습 임시 파일.
const LEFT: &str = ".tmp-rt_dumplock_none-123.dump";
const DRILL: &str = ".tmp-drill-123.dump";

/// lock 을 `lock_age_min` 분 전에 만든 것으로 두고 덤프를 한 번 돌린다. (rc, lock 남음, 로그, 남은 임시 파일 이름)
fn run(lock_age_min: u64) -> (i32, bool, String, Vec<&'static str>) {
    let home = Tmp::new("dump-lock-test");
    let lock = home.join("engram/backups/.engram-dump.lock");
    fs::create_dir_all(&lock).unwrap();
    let out = home.join("engram/backups");
    for n in [LEFT, DRILL] {
        fs::write(out.join(n), "plain").unwrap();
    }
    let t = SystemTime::now() - Duration::from_secs(lock_age_min * 60);
    File::open(&lock).unwrap().set_times(FileTimes::new().set_accessed(t).set_modified(t)).unwrap();
    let o = Command::new("/bin/bash")
        .arg(format!("{}/bin/engram-dump.sh", engram_ops::root()))
        .env_clear()
        .env("HOME", home.path())
        .env("PATH", "/usr/bin:/bin")
        // 다른 ENGRAM_* 는 주지 않는다. 잠금을 지나도 실제 DB 에 닿지 않게 없는 시험 DB 이름만 더한다
        .env("ENGRAM_DB", "rt_dumplock_none")
        .output()
        .unwrap();
    let log = fs::read_to_string(home.join("engram/logs/engram-dump.log")).unwrap_or_default();
    let left = [LEFT, DRILL].into_iter().filter(|n| out.join(n).exists()).collect();
    (o.status.code().unwrap_or(-1), lock.exists(), log, left)
}

#[test]
fn engram_dump_lock() {
    let mut t = Checks::new("test_engram_dump_lock");
    let (rc, kept, log, left) = run(1);
    t.check_d("L1 도는 중인 lock(1분) → rc 75, lock 그대로", rc == 75 && kept && log.contains("SKIP 이미 실행 중"), format!("rc={rc}"));
    t.check_d("L1b lock 을 못 잡으면 임시 파일을 건드리지 않음(도는 덤프의 것일 수 있다)", left == [LEFT, DRILL], format!("{left:?}"));
    let (rc, kept, log, left) = run(75);
    t.check_d(
        "L2 매시 실행보다 오래 도는 lock(75분) → 아직 안 치움, rc 75",
        rc == 75 && kept && !log.contains("오래된 lock") && left.len() == 2,
        format!("rc={rc}"),
    );
    let (rc, kept, log, left) = run(120);
    t.check_d(
        "L3 죽은 실행의 lock(120분) → 치우고 덤프 진행(age 확인에서 rc 4), 끝나면 lock 없음",
        rc == 4 && !kept && log.contains("오래된 lock 치움"),
        format!("rc={rc}"),
    );
    t.check_d(
        "L4 lock 을 잡으면 죽은 덤프의 평문 임시 파일을 치움, 복원 연습 것은 그대로",
        left == [DRILL] && log.contains(&format!("남은 임시 파일 치움 {LEFT}")),
        format!("{left:?}"),
    );
}
