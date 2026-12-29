//! 시뮬레이션 도구 자체의 시험. 판정기가 일부러 심은 고장을 잡는지 본다.
//!
//! 시험 하나하나가 같은 세계를 차례로 쓴다(앞 시험이 API 를 다시 띄우는 등). 그래서 목록을 차례로 도는
//! `harness = false` 시험이다. 사람(브라우저)은 이 실행 파일을 다시 띄워 쓰므로 맨 앞에서 `serve_if_asked` 를 부른다.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use engram_core::pg::lit_str;
use engram_sim::actors::{Act, Bot, Ledger, Person, St, request, together};
use engram_sim::check::{check_all, rule_r7};
use engram_sim::rng::Rng;
use engram_sim::scenarios::{day_steps, solo_script};
use engram_sim::world::World;
use engram_testkit::db::admin;
use engram_testkit::{Checks, Value, json};

const ACTORS: &[&str] = &["bot-a", "bot-b"];

fn act(op: &str, actor: &str, key: Option<&str>, status: St, target: Option<i64>, result: Value) -> Act {
    Act {
        actor: actor.into(),
        route: "http".into(),
        op: op.into(),
        target,
        key: key.map(Into::into),
        ms: 1.0,
        status,
        error: None,
        retried: false,
        result,
    }
}

fn cap(key: &str, status: u16, result: Value) -> Act {
    act("capture", "bot-a", Some(key), St::Code(status), None, result)
}

fn plain(actor: &str, op: &str, ms: f64, status: St) -> Act {
    Act {
        actor: actor.into(),
        route: "http".into(),
        op: op.into(),
        target: Some(1),
        key: None,
        ms,
        status,
        error: None,
        retried: false,
        result: json!({}),
    }
}

fn screen(op: &str, ms: f64, result: Value) -> Act {
    Act {
        actor: "user".into(),
        route: "screen".into(),
        op: op.into(),
        target: None,
        key: None,
        ms,
        status: St::Code(200),
        error: None,
        retried: false,
        result,
    }
}

fn caught(w: &World, acts: &[Act], rule: &str) -> bool {
    check_all(w, acts, &[], None, false).iter().any(|b| b.rule == rule)
}

fn caught_with(w: &World, acts: &[Act], rule: &str, since: Option<&str>, fault: bool) -> bool {
    check_all(w, acts, &[], since, fault).iter().any(|b| b.rule == rule)
}

fn capture(w: &World, key: &str, n: usize) -> Value {
    let items: Vec<Value> = (0..n).map(|i| json!({"kind": "task", "title": format!("{key} {i}")})).collect();
    w.capture(&json!(items), key, "원문", "bot-a")
}

fn add_link(w: &World, actor: &str, from: i64, to: i64) -> i64 {
    w.scalar(&format!("select core.add_link({}, {}, '{actor}', {from}, {to}, 'area', '{{}}'::jsonb, null)", lit_str(&w.host), w.epoch))
        .parse()
        .unwrap()
}

fn remove_link(w: &World, actor: &str, link: i64) {
    w.scalar(&format!("select core.remove_link({}, {}, '{actor}', {link}, null)", lit_str(&w.host), w.epoch));
}

fn test_clean_world_passes(c: &mut Checks, w: &World) {
    let got = check_all(w, &[], &[], None, false);
    c.check_d("씨앗만 넣은 세계는 어긴 것이 없다", got.is_empty(), format!("{got:?}"));
}

fn test_seed_is_decided_by_the_seed_number(c: &mut Checks, w: &World) {
    let s = &w.seeded;
    let n = (s.areas.len(), s.projects.len(), s.clients.len(), s.tasks.len(), s.notes.len(), s.events.len());
    c.check_d("씨앗 수가 계획과 같다", n == (4, 12, 4, 300, 150, 50), format!("{n:?}"));
    let n: i64 = w.scalar("select count(*) from core.links where kind in ('related', 'area', 'parent')").parse().unwrap();
    c.check_d("연결이 60개 이상이다", n >= 60, n);
}

fn test_r1_finds_lost_write(c: &mut Checks, w: &World) {
    c.check("R1 성공했다는 남기기가 DB 에 없으면 잡는다", caught(w, &[cap("없는 출처키", 201, json!({}))], "R1"));
}

fn test_r1_passes_a_real_write(c: &mut Checks, w: &World) {
    capture(w, "r1-진짜", 1);
    c.check("R1 진짜 남기기는 통과한다", !caught(w, &[cap("r1-진짜", 201, json!({"n": 1}))], "R1"));
}

fn test_r2_finds_a_rejected_write_left_behind(c: &mut Checks, w: &World) {
    capture(w, "r2-남은 것", 1);
    c.check("R2 거절됐다는 쓰기가 남아 있으면 잡는다", caught(w, &[cap("r2-남은 것", 409, json!({}))], "R2"));
}

fn test_r2_allows_a_later_success(c: &mut Checks, w: &World) {
    capture(w, "r2-재전송", 1);
    let acts = [cap("r2-재전송", 409, json!({})), cap("r2-재전송", 201, json!({"n": 1}))];
    c.check("R2 뒤에 성공한 재전송은 잡지 않는다", !caught(w, &acts, "R2"));
}

fn test_r3_finds_half_a_write(c: &mut Checks, w: &World) {
    capture(w, "r3-반쪽", 1);
    let a = act("capture", "bot-a", Some("r3-반쪽"), St::Timeout, None, json!({"n": 2}));
    c.check("R3 답을 못 받은 쓰기가 반쪽이면 잡는다", caught(w, &[a], "R3"));
}

fn test_r3_allows_nothing_or_everything(c: &mut Checks, w: &World) {
    capture(w, "r3-전부", 2);
    let acts = [
        act("capture", "bot-a", Some("r3-없음"), St::Timeout, None, json!({"n": 2})),
        act("capture", "bot-a", Some("r3-전부"), St::Timeout, None, json!({"n": 2})),
    ];
    c.check("R3 없거나 전부 있으면 통과한다", !caught(w, &acts, "R3"));
}

fn test_r4_finds_two_answers_for_one_key(c: &mut Checks, w: &World) {
    let acts = [cap("r4", 201, json!({"ids": [1]})), cap("r4", 200, json!({"ids": [2]}))];
    c.check("R4 같은 출처키가 다른 항목을 답하면 잡는다", caught(w, &acts, "R4"));
}

fn test_r5_finds_a_version_gap(c: &mut Checks, w: &World) {
    let i = w.seeded.tasks[0];
    w.run(&format!("update core.items set version = version + 5 where id = {i};"));
    let got = caught(w, &[], "R5");
    w.run(&format!("update core.items set version = version - 5 where id = {i};"));
    c.check("R5 판 번호가 끊기면 잡는다", got);
}

fn test_r6_finds_a_link_without_history(c: &mut Checks, w: &World) {
    let row = w.rows("select id, from_id, to_id, kind, created_by, occurred_at from core.links limit 1")[0].clone();
    w.run(&format!("delete from core.links where id = {};", row["id"]));
    let got = caught(w, &[], "R6");
    // 따옴표 글자로 넣는다. 열 형식(종류, 시각)으로 바뀌어야 해서 함수 식(lit_str)은 못 쓴다
    let text = |k: &str| row[k].as_str().unwrap().to_owned();
    w.run(&format!(
        "insert into core.links (id, from_id, to_id, kind, created_by, occurred_at) overriding system value values ({}, {}, {}, '{}', '{}', '{}');",
        row["id"],
        row["from_id"],
        row["to_id"],
        text("kind"),
        text("created_by"),
        text("occurred_at")
    ));
    c.check("R6 기록과 다른 연결을 잡는다", got);
}

fn test_r7_finds_a_wrong_inbox(c: &mut Checks, w: &World) {
    let wrong = |path: &str| {
        let mut out = w.get(path);
        if path.contains("name=") {
            out["todo"].as_array_mut().unwrap().push(json!({"id": -1}));
        }
        out
    };
    c.check("R7 인박스가 따로 센 값과 다르면 잡는다", !rule_r7(w, &wrong).is_empty());
}

fn test_r8_finds_a_wrong_name_on_the_history(c: &mut Checks, w: &World) {
    let i = w.seeded.tasks[1];
    let v: i64 = w.scalar(&format!("select version from core.items where id = {i}")).parse().unwrap();
    let done = w.update(i, v, &json!({"title": "이름표 시험"}), "bot-a")["item"]["version"].clone();
    let acts = [act("set", "bot-b", None, St::Code(200), Some(i), json!({"version": done}))];
    c.check("R8 변경 기록의 이름표가 장부와 다르면 잡는다", caught(w, &acts, "R8"));
}

fn test_r8_knows_a_link_has_one_name(c: &mut Checks, w: &World) {
    let (area, t) = (w.seeded.areas["건강"], w.seeded.tasks[2]);
    let made = w.get(&format!("/links?id={t}"));
    let link = add_link(w, "bot-a", t, area);
    let same: Vec<Act> = ["bot-a", "bot-b"].iter().map(|n| act("link", n, None, St::Code(200), Some(t), json!({"link": link}))).collect();
    c.check_d("R8 같은 연결을 함께 이은 봇은 잡지 않는다", !caught(w, &same, "R8"), made);
    let other = [act("link", "bot-b", None, St::Code(200), Some(t), json!({"link": link}))];
    c.check("R8 연결의 이름표가 장부에 없으면 잡는다", caught(w, &other, "R8"));
    remove_link(w, "bot-a", link);
}

fn test_r9_finds_a_server_error(c: &mut Checks, w: &World) {
    c.check("R9 5xx 를 잡는다", caught(w, &[cap("r9", 500, json!({}))], "R9"));
}

fn test_r10_finds_a_slow_write(c: &mut Checks, w: &World) {
    let slow: Vec<Act> = (0..20).map(|_| plain("bot-a", "set", 9000.0, St::Code(200))).collect();
    c.check("R10 느린 쓰기를 잡는다", caught(w, &slow, "R10"));
    let quick: Vec<Act> = (0..20).map(|_| plain("bot-a", "set", 10.0, St::Code(200))).collect();
    c.check("R10 빠른 쓰기는 통과한다", !caught(w, &quick, "R10"));
}

fn test_same_seed_same_script(c: &mut Checks, w: &World) {
    let script = |n: u64| solo_script("A2", &mut Rng::new(n), &w.seeded, 20);
    let (a, b, d) = (script(7), script(7), script(8));
    c.check("같은 시드는 같은 대본이다", a == b && a.len() == 20);
    c.check("다른 시드는 다른 대본이다", a != d);
}

fn test_routes_record_same_shape(c: &mut Checks, w: &World) {
    let ledger = Ledger::default();
    let (http_bot, cli_bot) = (Bot::new("bot-a", "http", w, &ledger, "t"), Bot::new("bot-b", "cli", w, &ledger, "t"));
    let items = json!([{"kind": "task", "title": "통로 시험", "areas": ["건강"]}]);
    http_bot.capture(&items, None, None);
    cli_bot.capture(&items, None, None);
    let acts = ledger.acts();
    let (a, b) = (&acts[0], &acts[1]);
    c.check_d("두 통로 모두 성공으로 적힌다", a.status == St::Code(201) && b.status == St::Code(200), format!("{a:?} {b:?}"));
    let filled = |x: &Act| x.result["ids"].as_array().is_some_and(|v| !v.is_empty());
    c.check_d(
        "두 통로 모두 항목 번호를 적는다",
        filled(a) && filled(b) && a.result["n"] == 1 && b.result["n"] == 1,
        format!("{a:?} {b:?}"),
    );
    let (ida, idb) = (a.result["ids"][0].as_i64().unwrap(), b.result["ids"][0].as_i64().unwrap());
    http_bot.set(ida, http_bot.version(ida), &json!({"title": "통로 시험 고침"}));
    cli_bot.set(idb, cli_bot.version(idb), &json!({"title": "통로 시험 고침"}));
    let done: Vec<Act> = ledger.acts().into_iter().filter(|x| x.op == "set").collect();
    c.check_d("두 통로의 고치기가 판을 적는다", done.iter().all(|x| x.result["version"] == 2), format!("{done:?}"));
    let stale = cli_bot.set(idb, 1, &json!({"title": "낡은 판"}));
    let last = ledger.last();
    c.check_d(
        "낡은 판은 409 로 적힌다",
        last.status == St::Code(409) && last.error.as_deref() == Some("version_conflict"),
        format!("{last:?}"),
    );
    c.check("CLI 도 몸통을 돌려준다", !stale.is_null());
}

fn test_mcp_route_reads(c: &mut Checks, w: &World) {
    let ledger = Ledger::default();
    let bot = Bot::new("bot-a", "mcp", w, &ledger, "t");
    bot.read("search", &json!({"q": "할 일"}));
    bot.read("item", &json!({"id": w.seeded.tasks[0]}));
    bot.close();
    let got: Vec<St> = ledger.acts().iter().map(|a| a.status.clone()).collect();
    c.check_d("MCP 통로가 읽는다", got == [St::Code(200), St::Code(200)], format!("{:?}", ledger.acts()));
}

fn test_together_starts_at_once(c: &mut Checks, w: &World) {
    let ledger = Ledger::default();
    let bots: Vec<Bot> = ["bot-a", "bot-b"].iter().map(|n| Bot::new(n, "http", w, &ledger, "t")).collect();
    let i = w.seeded.tasks[5];
    let v = bots[0].version(i);
    let n = ledger.len();
    together(bots.iter().map(|b| Box::new(move || b.set(i, v, &json!({"title": format!("경쟁 {}", b.name)}))) as Box<_>).collect());
    let mut codes: Vec<String> = ledger.since(n).iter().map(|a| a.status.to_string()).collect();
    codes.sort();
    c.check_d("같은 판으로 동시에 고치면 하나만 된다", codes == ["200", "409"], format!("{codes:?}"));
}

fn test_r11_finds_lost_text(c: &mut Checks, w: &World) {
    let lost = screen("lost_text", 0.0, json!({"lost_text": "본문"}));
    c.check("R11 사람이 친 글이 사라지면 잡는다", caught(w, &[lost], "R11"));
    let broken = screen("open", 10.0, json!({"console": ["TypeError: x"]}));
    c.check("R11 화면 오류를 잡는다", caught(w, &[broken], "R11"));
    let fine = screen("open", 10.0, json!({"console": []}));
    c.check("R11 조용한 화면은 통과한다", !caught(w, &[fine], "R11"));
}

/// 시험 DB 에 붙어 잠자는 psql. 끊기·닫기 시험이 쥐고 있는 연결이다.
fn hold(w: &World, secs: u32) -> std::process::Child {
    let mut cmd = Command::new(w.pg_bin().join("psql"));
    cmd.args(w.psql_args()).args(["-X", "-d", &w.db, "-c", &format!("select pg_sleep({secs})")]);
    cmd.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap()
}

fn test_faults_touch_only_sim(c: &mut Checks, w: &World) {
    let mut h = hold(w, 20);
    std::thread::sleep(Duration::from_millis(500));
    let killed = w.kill_connections();
    let _ = h.wait();
    c.check_d("연결 끊기는 시험 DB 만 건드린다", !killed.is_empty() && killed.iter().all(|d| *d == w.db), format!("{killed:?}"));
    let before = w.api_pid();
    w.restart_api();
    c.check("API 재시작은 시험 프로세스만 바꾼다", w.api_pid() != before && w.get("/health")["ok"] == true);
    w.read_only(true);
    let ledger = Ledger::default();
    Bot::new("bot-a", "http", w, &ledger, "t").capture(&json!([{"kind": "task", "title": "읽기 전용 시험"}]), None, None);
    let last = ledger.last();
    c.check_d("읽기 전용이면 쓰기가 423 이다", last.status == St::Code(423), format!("{last:?}"));
    w.read_only(false);
    w.dump();
    c.check("덤프는 시험 폴더에 쓴다", w.work().join("sim.dump").exists());
}

fn test_day_mix_ratio(c: &mut Checks, w: &World) {
    let steps = day_steps(&mut Rng::new(1), &w.seeded, 3000);
    let share = |d: &str| steps.iter().filter(|s| s["do"] == d).count() as f64 / steps.len() as f64;
    let (cap, set, link) = (share("capture"), share("set"), share("link"));
    c.check_d(
        "하루 대본의 비율이 맞다",
        (cap - 0.60).abs() < 0.03 && (set - 0.25).abs() < 0.03 && (link - 0.10).abs() < 0.03,
        format!("{cap} {set} {link}"),
    );
    c.check("같은 시드는 같은 하루다", steps == day_steps(&mut Rng::new(1), &w.seeded, 3000));
}

fn test_r9_finds_an_unanswered_call(c: &mut Checks, w: &World) {
    let a = act("capture", "bot-a", Some("멈춤"), St::Timeout, None, json!({"n": 1}));
    c.check("R9 시간 초과를 잡는다", caught(w, &[a], "R9"));
    c.check("R9 연결 안 됨을 잡는다", caught(w, &[act("today", "bot-a", None, St::Down, None, json!({}))], "R9"));
}

fn test_r9_forgives_a_recovered_call_only_in_fault_stage(c: &mut Checks, w: &World) {
    capture(w, "복구", 1);
    let acts = [act("capture", "bot-a", Some("복구"), St::Timeout, None, json!({"n": 1})), cap("복구", 200, json!({"n": 1}))];
    let got: Vec<_> = check_all(w, &acts, &[], None, true).into_iter().filter(|b| b.rule == "R9").collect();
    c.check_d("R9 장애 단계에서 재전송으로 복구된 호출은 넘긴다", got.is_empty(), format!("{got:?}"));
    c.check("R9 평소에는 복구돼도 잡는다", caught(w, &acts, "R9"));
    let alone = [act("capture", "bot-a", Some("복구 안 됨"), St::Timeout, None, json!({"n": 1}))];
    c.check("R9 장애 단계에서도 복구 안 된 호출은 잡는다", caught_with(w, &alone, "R9", None, true));
}

fn test_r9_finds_a_run_with_no_success(c: &mut Checks, w: &World) {
    c.check("R9 성공이 하나도 없는 판을 잡는다", caught(w, &[act("today", "bot-a", None, St::Code(409), None, json!({}))], "R9"));
}

fn test_mcp_that_died_is_not_success(c: &mut Checks, w: &World) {
    let ledger = Ledger::default();
    let bot = Bot::new("bot-a", "mcp", w, &ledger, "t");
    bot.read("item", &json!({"id": w.seeded.tasks[0]}));
    bot.kill_mcp();
    bot.read("item", &json!({"id": w.seeded.tasks[0]}));
    bot.forget_mcp();
    let last = ledger.last();
    c.check_d("죽은 MCP 는 성공으로 적지 않는다", last.status == St::Down, format!("{last:?}"));
}

fn test_r8_ignores_links_made_before_the_run(c: &mut Checks, w: &World) {
    let (area, t) = (w.seeded.areas["공부"], w.seeded.tasks[3]);
    let link = add_link(w, "seed", t, area);
    let since = w.scalar("select now()");
    let acts = [act("link", "bot-a", None, St::Code(200), Some(t), json!({"link": link}))];
    c.check("R8 판 전에 있던 연결은 잡지 않는다", !caught_with(w, &acts, "R8", Some(&since), false));
    remove_link(w, "seed", link);
}

fn test_r10_counts_timeouts_as_slow(c: &mut Checks, w: &World) {
    let mut acts: Vec<Act> = (0..18).map(|_| plain("bot-a", "set", 10.0, St::Code(200))).collect();
    acts.extend((0..2).map(|_| plain("bot-a", "set", 30000.0, St::Timeout)));
    c.check("R10 시간 초과를 느린 것으로 센다", caught(w, &acts, "R10"));
}

fn test_r10_does_not_call_a_quick_500_slow(c: &mut Checks, w: &World) {
    let mut acts: Vec<Act> = (0..9).map(|_| plain("bot-a", "set", 20.0, St::Code(200))).collect();
    let mut bad = plain("bot-a", "set", 20.0, St::Code(500));
    bad.error = Some("db_error".into());
    acts.push(bad);
    c.check("R10 빠른 500 은 느린 것이 아니다", !caught(w, &acts, "R10"));
}

fn test_r10_skips_recovered_calls_in_fault_stage(c: &mut Checks, w: &World) {
    let quick = |k: String, ms: f64, status: St| Act { key: Some(k), target: None, ..plain("bot-a", "capture", ms, status) };
    let mut acts: Vec<Act> = (0..9).map(|i| quick(format!("k{i}"), 20.0, St::Code(201))).collect();
    acts.push(quick("k0".into(), 0.0, St::Cut));
    c.check("R10 장애 단계의 끊긴 호출은 느린 것으로 세지 않는다", !caught_with(w, &acts, "R10", None, true));
}

fn test_r1_knows_a_purged_project(c: &mut Checks, w: &World) {
    let acts = [
        act("project", "bot-a", Some("지운 영역"), St::Code(201), None, json!({"made": -9})),
        act("purge", "bot-a", None, St::Code(200), None, json!({"key": "지운 영역"})),
    ];
    c.check("R1 지운 프로젝트는 없어도 된다", !caught(w, &acts, "R1"));
}

fn test_r8_knows_a_person_linked_first(c: &mut Checks, w: &World) {
    let (area, t) = (w.seeded.areas["집안일"], w.seeded.tasks[4]);
    let since = w.scalar("select now()");
    let link = add_link(w, "user", t, area);
    let acts = [act("link", "bot-a", None, St::Code(200), Some(t), json!({"link": link})), screen("area", 5.0, json!({}))];
    c.check("R8 사람이 먼저 이은 연결은 잡지 않는다", !caught_with(w, &acts, "R8", Some(&since), false));
    remove_link(w, "user", link);
}

fn test_r1_checks_every_kind_of_write(c: &mut Checks, w: &World) {
    capture(w, "r1-개수", 1);
    c.check("R1 남기기 항목 수가 다르면 잡는다", caught(w, &[cap("r1-개수", 201, json!({"n": 2}))], "R1"));
    c.check("R1 없는 프로젝트를 잡는다", caught(w, &[act("project", "bot-a", None, St::Code(201), None, json!({"made": -5}))], "R1"));
    c.check("R1 없는 하루 노트를 잡는다", caught(w, &[act("daily", "bot-a", None, St::Code(200), None, json!({"made": -6}))], "R1"));
    let link: i64 = w.scalar("select id from core.links limit 1").parse().unwrap();
    c.check(
        "R1 뗐다는 연결이 남아 있으면 잡는다",
        caught(w, &[act("unlink", "bot-a", None, St::Code(200), None, json!({"gone": link}))], "R1"),
    );
}

fn test_down_keeps_the_reason(c: &mut Checks, _w: &World) {
    let (status, out) = request(1, "GET", "/health", None, Duration::from_secs(2));
    c.check_d(
        "닿지 않으면 이유를 남긴다",
        status == St::Down && out["error"].as_str().is_some_and(|e| !e.is_empty()),
        format!("{status:?} {out}"),
    );
}

fn test_person_sees_server_errors(c: &mut Checks, w: &World) {
    let ledger = Ledger::default();
    let p = Person::new(w, &ledger, "desktop");
    w.stop_api();
    p.run("open", json!({"path": "/tasks"}));
    p.close();
    w.restart_api();
    c.check_d("R11 화면 뒤의 5xx 를 잡는다", caught(w, &ledger.acts(), "R11"), format!("{:?}", ledger.acts()));
}

fn test_close_survives_a_held_connection(c: &mut Checks) {
    let w = World::open(&actors(), false, false);
    let mut h = hold(&w, 30);
    std::thread::sleep(Duration::from_millis(500));
    let (db, work) = (w.db.clone(), w.work().to_path_buf());
    drop(w);
    let _ = h.wait();
    let gone = admin("postgres", &format!("select count(*) from pg_database where datname = '{db}'")).unwrap();
    c.check_d(
        "연결이 남아 있어도 닫으면 시험 DB 와 임시 폴더가 사라진다",
        gone == "0" && !work.exists(),
        format!("{gone} {}", work.exists()),
    );
}

fn wait_until(secs: f64, mut test: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs_f64(secs);
    while Instant::now() < end {
        if test() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

fn test_models_stub_stands_in(c: &mut Checks) {
    let w = World::open(&actors(), false, true);
    let ledger = Ledger::default();
    let bot = Bot::new("bot-a", "http", &w, &ledger, "t");
    c.check_d("가짜 모델 서버가 붙는다", wait_until(8.0, || w.get("/health")["embed"] == true), w.get("/health"));
    bot.capture(&json!([{"kind": "note", "title": "모델이 색인할 말"}]), None, None);
    c.check("쓰면 색인이 돈다", wait_until(8.0, || w.scalar("select count(*) from search.embeddings") != "0"));
    w.stop_models();
    bot.capture(&json!([{"kind": "note", "title": "모델 없이 남기는 말"}]), None, None);
    let last = ledger.last();
    c.check_d("모델이 죽어도 남긴다", last.status == St::Code(201), format!("{last:?}"));
}

/// 포트는 빈 것을 고른다. 별도 Postgres 가 그 포트이고 바탕 설정의 DB 포트가 아닌지 본다.
fn test_own_cluster_is_apart(c: &mut Checks) {
    let w = World::open(&actors(), true, false);
    let port = w.scalar("show port");
    let live = match engram_testkit::db::base().db().get("port") {
        Some(toml::Value::Integer(n)) => n.to_string(),
        Some(toml::Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    let mine = w.cluster_port().map(|p| p.to_string());
    c.check_d("별도 Postgres 는 운영 포트가 아니다", Some(&port) == mine.as_ref() && port != live, &port);
    c.check("별도 Postgres 에도 마이그레이션이 든다", w.get("/projects?subkind=area") == json!([]));
}

fn actors() -> Vec<String> {
    ACTORS.iter().map(|s| (*s).to_owned()).collect()
}

type Test = fn(&mut Checks, &World);

const TESTS: &[(&str, Test)] = &[
    ("test_clean_world_passes", test_clean_world_passes),
    ("test_seed_is_decided_by_the_seed_number", test_seed_is_decided_by_the_seed_number),
    ("test_r1_finds_lost_write", test_r1_finds_lost_write),
    ("test_r1_passes_a_real_write", test_r1_passes_a_real_write),
    ("test_r2_finds_a_rejected_write_left_behind", test_r2_finds_a_rejected_write_left_behind),
    ("test_r2_allows_a_later_success", test_r2_allows_a_later_success),
    ("test_r3_finds_half_a_write", test_r3_finds_half_a_write),
    ("test_r3_allows_nothing_or_everything", test_r3_allows_nothing_or_everything),
    ("test_r4_finds_two_answers_for_one_key", test_r4_finds_two_answers_for_one_key),
    ("test_r5_finds_a_version_gap", test_r5_finds_a_version_gap),
    ("test_r6_finds_a_link_without_history", test_r6_finds_a_link_without_history),
    ("test_r7_finds_a_wrong_inbox", test_r7_finds_a_wrong_inbox),
    ("test_r8_finds_a_wrong_name_on_the_history", test_r8_finds_a_wrong_name_on_the_history),
    ("test_r8_knows_a_link_has_one_name", test_r8_knows_a_link_has_one_name),
    ("test_r9_finds_a_server_error", test_r9_finds_a_server_error),
    ("test_r10_finds_a_slow_write", test_r10_finds_a_slow_write),
    ("test_same_seed_same_script", test_same_seed_same_script),
    ("test_routes_record_same_shape", test_routes_record_same_shape),
    ("test_mcp_route_reads", test_mcp_route_reads),
    ("test_together_starts_at_once", test_together_starts_at_once),
    ("test_r11_finds_lost_text", test_r11_finds_lost_text),
    ("test_faults_touch_only_sim", test_faults_touch_only_sim),
    ("test_day_mix_ratio", test_day_mix_ratio),
    ("test_r9_finds_an_unanswered_call", test_r9_finds_an_unanswered_call),
    ("test_r9_forgives_a_recovered_call_only_in_fault_stage", test_r9_forgives_a_recovered_call_only_in_fault_stage),
    ("test_r9_finds_a_run_with_no_success", test_r9_finds_a_run_with_no_success),
    ("test_mcp_that_died_is_not_success", test_mcp_that_died_is_not_success),
    ("test_r8_ignores_links_made_before_the_run", test_r8_ignores_links_made_before_the_run),
    ("test_r10_counts_timeouts_as_slow", test_r10_counts_timeouts_as_slow),
    ("test_r1_checks_every_kind_of_write", test_r1_checks_every_kind_of_write),
    ("test_down_keeps_the_reason", test_down_keeps_the_reason),
    ("test_person_sees_server_errors", test_person_sees_server_errors),
    ("test_r10_does_not_call_a_quick_500_slow", test_r10_does_not_call_a_quick_500_slow),
    ("test_r10_skips_recovered_calls_in_fault_stage", test_r10_skips_recovered_calls_in_fault_stage),
    ("test_r1_knows_a_purged_project", test_r1_knows_a_purged_project),
    ("test_r8_knows_a_person_linked_first", test_r8_knows_a_person_linked_first),
];

/// 패닉을 확인 하나의 실패로 바꾼다.
fn guarded(c: &mut Checks, name: &str, f: impl FnOnce(&mut Checks)) {
    if let Err(e) = catch_unwind(AssertUnwindSafe(|| f(c))) {
        c.check_d(name, false, engram_sim::panic_text(&e));
    }
}

fn main() {
    engram_sim::people::serve_if_asked();
    let mut c = Checks::new("sim.rs");
    {
        let mut w = World::open(&actors(), false, false);
        w.seed(1);
        for (name, t) in TESTS {
            guarded(&mut c, name, |c| t(c, &w));
        }
    }
    guarded(&mut c, "test_close_survives_a_held_connection", test_close_survives_a_held_connection);
    guarded(&mut c, "test_models_stub_stands_in", test_models_stub_stands_in);
    // 따로 띄우는 Postgres 는 initdb 를 이 사용자로 돌린다. 클라우드 시험 상자는 root 라 initdb 가 거절하니 맥에서만 본다
    if cfg!(target_os = "macos") {
        guarded(&mut c, "test_own_cluster_is_apart", test_own_cluster_is_apart);
    } else {
        println!("SKIP test_own_cluster_is_apart — 맥에서만(클라우드 상자는 root 라 initdb 가 거절한다)");
    }
}
