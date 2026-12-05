//! `engram_core::pg::Pg` 의 연결 다시 쓰기. 다시 쓴 연결에 앞 쿼리의 세션 상태가 남지 않고, 끊긴 연결은 버리고 새로 붙는다.

use engram_core::pg::{Pg, PgFail};
use engram_testkit::db::{TestDb, admin, block};

async fn pid(pg: &Pg) -> String {
    pg.scalar("select pg_backend_pid()").await.unwrap()
}

#[test]
fn reused_connection_starts_clean() {
    let db = TestDb::empty("pgreuse");
    let pg = db.pg();
    block(async {
        let first = pid(&pg).await;
        assert_eq!(pid(&pg).await, first, "쉬던 연결을 다시 써야 한다");

        // 세션에 남을 만한 것을 모두 남긴다
        pg.run(
            "select set_config('engram.leak', 'on', false);\n\
             set statement_timeout = 1234;\n\
             create temp table leak (x int);\n\
             select pg_advisory_lock(4242);\n\
             prepare leak_plan as select 1;\n\
             listen leak_channel;",
        )
        .await
        .unwrap();

        let seen = pg
            .scalar(
                "select concat_ws(',', pg_backend_pid(),
                   coalesce(nullif(current_setting('engram.leak', true), ''), '-'),
                   current_setting('statement_timeout'),
                   coalesce(to_regclass('pg_temp.leak')::text, '-'),
                   (select count(*) from pg_locks where locktype = 'advisory' and objid = 4242),
                   (select count(*) from pg_prepared_statements),
                   (select count(*) from pg_listening_channels()))",
            )
            .await
            .unwrap();
        assert_eq!(seen, format!("{first},-,110s,-,0,0,0"), "다시 쓴 연결에 앞 쿼리의 세션 상태가 남음");
    });
}

#[test]
fn unfinished_or_failed_connections_are_dropped() {
    let db = TestDb::empty("pgreuse");
    let pg = db.pg();
    block(async {
        let first = pid(&pg).await;
        // 끝나지 않은 트랜잭션: discard all 이 실패해 그 연결은 버려야 한다
        pg.run("begin; create table half (x int);").await.unwrap();
        let after_open = pid(&pg).await;
        assert_ne!(after_open, first, "끝나지 않은 트랜잭션의 연결을 다시 씀");
        assert_eq!(pg.scalar("select to_regclass('public.half') is null").await.unwrap(), "t", "버린 트랜잭션이 커밋됨");

        // 실패한 쿼리의 연결도 버린다
        assert_eq!(pg.run("select 1 / 0").await, Err(PgFail::Error));
        assert_ne!(pid(&pg).await, after_open, "실패한 쿼리의 연결을 다시 씀");
    });
}

#[test]
fn recovers_when_the_server_drops_idle_connections() {
    let db = TestDb::empty("pgreuse");
    let pg = db.pg();
    block(async {
        let first = pid(&pg).await;
        // DB 재시작처럼 쉬던 연결을 서버가 내린다
        admin("postgres", &format!("select pg_terminate_backend({first})")).unwrap();
        let mut n = 0;
        while n < 50 && admin("postgres", &format!("select count(*) from pg_stat_activity where pid = {first}")).unwrap() != "0" {
            std::thread::sleep(std::time::Duration::from_millis(20));
            n += 1;
        }
        let next = pid(&pg).await;
        assert_ne!(next, first);
        assert_eq!(pid(&pg).await, next, "새로 붙은 연결은 다시 쓴다");

        // 쉬던 연결이 여럿 끊겨도 쿼리 하나는 실패하지 않는다
        let (a, b) =
            tokio::join!(pg.scalar("select pg_backend_pid() from pg_sleep(0.2)"), pg.scalar("select pg_backend_pid() from pg_sleep(0.2)"));
        let (a, b) = (a.unwrap(), b.unwrap());
        admin("postgres", &format!("select pg_terminate_backend(pid) from pg_stat_activity where pid in ({a}, {b})")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(pg.scalar("select 7").await.unwrap(), "7");
    });
}

#[test]
fn a_query_cut_after_sending_is_not_sent_again() {
    let db = TestDb::empty("pgreuse");
    db.admin(&format!("create table once (x int); grant insert, select on once to {}", engram_testkit::db::base().db_user()));
    let pg = db.pg();
    let name = db.name.clone();
    block(async {
        // 쉬던 연결을 하나 만들어 둔다. 다시 쓴 연결이 쿼리 도중 끊기는 경우를 본다
        pid(&pg).await;
        // 쓰기는 커밋된 뒤 같은 쿼리 안에서 연결이 끊긴다
        let cutter = std::thread::spawn(move || {
            for _ in 0..250 {
                let cut = admin(
                    "postgres",
                    &format!(
                        "select count(pg_terminate_backend(pid)) from pg_stat_activity \
                         where datname = '{name}' and query like '%pg_sleep(3)%' and wait_event = 'PgSleep'"
                    ),
                )
                .unwrap();
                if cut != "0" {
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            false
        });
        let got = pg.run("insert into once values (1); commit; select pg_sleep(3);").await;
        assert!(cutter.join().unwrap(), "쿼리 도중 연결을 끊지 못함");
        assert!(got.is_err(), "끊긴 쿼리가 성공으로 돌아옴: {got:?}");
        assert_eq!(pg.scalar("select count(*) from once").await.unwrap(), "1", "보낸 뒤 끊긴 쓰기를 다시 보냄");
    });
}
