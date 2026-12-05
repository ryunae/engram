//! 장치 자체의 시험. 시험 DB 가 `rt_` 이름으로만 생기고, 마이그레이션되고, 끝나면 사라지는지 본다.

use engram_testkit::db::{TestDb, guard, leftover, sweep_dead};

#[test]
fn live_names_are_refused() {
    for bad in ["knowledge", "engram_restore_check", "rt_A", "postgres", "rt_x;drop", "kbrc_test_1"] {
        assert!(std::panic::catch_unwind(|| guard(bad)).is_err(), "{bad}");
    }
    guard("rt_ok_1");
}

#[test]
fn migrated_db_lives_and_goes() {
    let name = {
        let db = TestDb::migrated("testkit");
        assert!(db.name.starts_with("rt_testkit_"));
        assert_eq!(db.scalar("select count(*) > 30 from public.schema_migrations").unwrap(), "t");
        assert_eq!(db.call("select jsonb_build_object('a', 1)"), engram_testkit::json!({"a": 1}));
        // 앱의 연결은 DB 가 문장을 스스로 끊게 한다. 손님이 먼저 포기해도 서버에 문장이 남지 않는다
        assert_eq!(db.scalar("show statement_timeout").unwrap(), "110s");
        assert_eq!(db.scalar("set statement_timeout = 200; select pg_sleep(2)"), Err(engram_core::pg::PgFail::Timeout));
        db.name.clone()
    };
    assert!(!leftover().contains(&name), "{name} 가 남음");
}

#[test]
fn sweep_drops_dead_owners_and_keeps_live_ones() {
    // 끝나고 거둔 자식의 pid 는 죽은 pid 다
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let dead_pid = child.id();
    child.wait().unwrap();
    let orphan = TestDb::named(&format!("rt_sweep_{dead_pid}_0"));
    let mine = TestDb::empty("sweep");
    // 지운 수는 보지 않는다. 옆에서 도는 검사가 먼저 치웠을 수 있다
    sweep_dead();
    let left = leftover();
    assert!(!left.contains(&orphan.name), "죽은 pid 의 {} 가 남음", orphan.name);
    assert!(left.contains(&mine.name), "살아 있는 pid 의 {} 를 지움", mine.name);
}

#[test]
fn fake_server_answers_and_stops() {
    use engram_testkit::fake::{Fake, Reply};
    use engram_testkit::{http, json};
    let port = {
        let f = Fake::start(|r| (r.path != "/drop").then(|| Reply::json(201, &json!({"m": r.method, "p": r.path, "b": r.json()}))));
        let (s, b) = http::call(f.port, "POST", "/x?q=1", Some(&json!({"a": "가"})));
        assert_eq!((s, b), (201, json!({"m": "POST", "p": "/x?q=1", "b": {"a": "가"}})));
        f.port
    };
    // 가짜 서버는 멈췄어도 포트가 잠깐 더 받을 수 있다. 소켓을 만든 순간에 옆 시험이 띄운 프로세스가 듣는 소켓을 물려받으면
    // (macOS 는 소켓을 만든 뒤에 따로 「실행 때 닫기」를 붙인다) 그 프로세스가 끝날 때까지 열려 있다. 그래서 닫힐 때까지 잠깐 기다린다.
    let closed = (0..40).any(|n| {
        if n > 0 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        std::net::TcpStream::connect(("127.0.0.1", port)).is_err()
    });
    assert!(closed, "멈춘 뒤 2초가 지나도 받음");
}
