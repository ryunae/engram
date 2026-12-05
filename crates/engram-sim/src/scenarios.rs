//! 시나리오 표. 대본은 시드로 정해지는 자료이고 `play` 가 실제 봇으로 돌린다.
//! 시나리오가 패닉하면 그 판은 중단(crashed)이다.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use engram_core::{CHECKED, ROUTINE};
use engram_testkit::time::Dt;
use engram_testkit::{Tmp, Value, http, json};
use indexmap::IndexMap;

use crate::actors::{Act, Bot, Job, Ledger, Person, St, argv, job, together};
use crate::check::Breach;
use crate::rng::Rng;
use crate::world::{Seeded, World, lock};

const CELLS: [&str; 3] = ["오전", "오후", "밤"];

fn daily_spec() -> Value {
    let props: Vec<Value> = ["오전", "오후", "밤"]
        .iter()
        .map(|n| json!({"name": n, "aliases": [], "format": "text", "required": false, "options": [], "ref_kind": null}))
        .collect();
    json!({"name": "날씨", "kind": "note", "statuses": [], "subkinds": [], "props": props})
}

fn prop(name: &str) -> Value {
    json!({"name": name, "aliases": [], "format": "text", "required": false, "options": [], "ref_kind": null})
}

/// KST 오늘에서 n 일 전(음수면 뒤). `2026-11-08`.
pub fn days_ago(n: i64) -> String {
    let (y, m, d) = Dt::now_kst().ymd();
    Dt::date(y, m, d).days(-n).fmt("%Y-%m-%d")
}

pub struct Ctx<'a> {
    pub world: &'a World,
    pub ledger: &'a Ledger,
    pub rng: Mutex<Rng>,
    pub seed: u64,
    pub tag: String,
    pub breaches: Mutex<Vec<Breach>>,
    pub notes: Mutex<Vec<String>>,
    bots: Mutex<IndexMap<(String, String), Arc<Bot<'a>>>>,
    people: Mutex<Vec<Arc<Person<'a>>>>,
}

impl<'a> Ctx<'a> {
    pub fn new(world: &'a World, ledger: &'a Ledger, seed: u64, tag: &str) -> Ctx<'a> {
        Ctx {
            world,
            ledger,
            rng: Mutex::new(Rng::new(format!("{seed}:{tag}"))),
            seed,
            tag: tag.into(),
            breaches: Mutex::default(),
            notes: Mutex::default(),
            bots: Mutex::default(),
            people: Mutex::default(),
        }
    }

    pub fn person(&self, device: &str) -> Arc<Person<'a>> {
        let p = Arc::new(Person::new(self.world, self.ledger, device));
        lock(&self.people).push(p.clone());
        p
    }

    pub fn bot(&self, name: &str) -> Arc<Bot<'a>> {
        self.bot_on(name, "http")
    }

    pub fn bot_on(&self, name: &str, route: &str) -> Arc<Bot<'a>> {
        lock(&self.bots)
            .entry((name.into(), route.into()))
            .or_insert_with(|| Arc::new(Bot::new(name, route, self.world, self.ledger, &self.tag)))
            .clone()
    }

    pub fn expect(&self, cond: bool, detail: impl Into<String>) {
        if !cond {
            lock(&self.breaches).push(Breach::new("S", detail));
        }
    }

    /// 봇과 사람을 닫는다.
    pub fn close(&self) {
        lock(&self.bots).values().for_each(|b| b.close());
        lock(&self.people).iter().for_each(|p| p.close());
    }
}

pub struct Scenario {
    pub id: &'static str,
    pub stage: &'static str,
    pub title: &'static str,
    pub run: fn(&Ctx),
    pub people: bool,
    /// 이 판에서 일부러 넘기는 규칙.
    pub allow: &'static [&'static str],
}

const fn sc(id: &'static str, stage: &'static str, title: &'static str, run: fn(&Ctx)) -> Scenario {
    Scenario { id, stage, title, run, people: false, allow: &[] }
}

const fn person(id: &'static str, stage: &'static str, title: &'static str, run: fn(&Ctx)) -> Scenario {
    Scenario { id, stage, title, run, people: true, allow: &[] }
}

const fn allowing(id: &'static str, stage: &'static str, title: &'static str, run: fn(&Ctx), allow: &'static [&'static str]) -> Scenario {
    Scenario { id, stage, title, run, people: false, allow }
}

/// 시나리오 전부. 정의 차례다.
pub const SCENARIOS: &[Scenario] = &[
    sc("A1", "solo", "남기기, 영역 포함", |c| solo(c, "A1", &["http", "cli"])),
    sc("A2", "solo", "고치기", |c| solo(c, "A2", &["http", "cli"])),
    sc("A3", "solo", "완료, 취소, 담당", |c| solo(c, "A3", &["http", "cli"])),
    sc("A4", "solo", "노트, 작업일지, 일정", |c| solo(c, "A4", &["http", "cli"])),
    sc("A5", "solo", "프로젝트 만들기, 별칭", |c| solo(c, "A5", &["http"])),
    sc("A6", "solo", "연결과 영역 잇고 떼기", |c| solo(c, "A6", &["http", "cli"])),
    sc("A7", "solo", "하루 노트", |c| solo(c, "A7", &["http"])),
    sc("A8", "solo", "읽기", |c| solo(c, "A8", &["http", "cli", "mcp"])),
    sc("A7b", "solo", "루틴 더하기, 체크, 고치기", routine_alone),
    sc("A10", "solo", "원문 지우기", purge_alone),
    sc("B1", "same", "같은 할 일을 같은 판으로 동시에 고친다", same_task),
    sc("B2", "same", "한 봇이 같은 출처키로 동시에 보낸다", same_key),
    sc("B3", "same", "같은 할 일의 담당을 동시에 맡는다", same_claim),
    sc("B4", "same", "같은 영역 연결을 동시에 잇고 뗀다", same_link),
    sc("B5", "same", "같은 날 같은 노트의 칸을 동시에 채운다", same_daily),
    sc("B6", "same", "같은 루틴 정의를 동시에 고친다", same_routine),
    sc("B7", "same", "같은 이름의 프로젝트와 별칭을 동시에 만든다", same_name),
    sc("B8", "same", "두 프로젝트를 서로의 부모로 동시에 묶는다", same_parent),
    sc("B9", "same", "같은 틀을 동시에 고친다", same_type),
    sc("B10", "same", "같은 원문을 동시에 지운다", same_purge),
    person("A9", "solo", "캔버스에서 끌어 옮긴다", board_alone),
    person("A11", "solo", "빠른 입력과 후보", quick_add),
    person("A12", "solo", "화면에서 프로젝트와 할 일을 완전히 지운다", purge_on_screen),
    person("A13", "solo", "화면에서 옛 변경 기록을 지운다", clear_on_screen),
    person("C1", "mixed", "사람이 고치는 사이 봇이 같은 일을 바꾼다", edit_under_person),
    person("C13", "mixed", "사람이 고치는 사이 봇이 다른 칸을 바꾼다", edit_other_field),
    person("C14", "mixed", "일 페이지에서 고치는 사이 봇이 바꾼다", edit_item_page),
    person("C15", "mixed", "루틴 이름을 고치는 사이 봇이 루틴을 바꾼다", edit_routine),
    person("C16", "mixed", "끝에 줄바꿈이 있는 본문을 봇이 바꾸는 사이 사람이 제목만 고친다", edit_title_only),
    person("C17", "mixed", "긴 본문의 일을 고치는 사이 봇이 바꾼다", edit_long_body),
    person("C18", "mixed", "프로젝트 요약을 고치는 사이 봇도 요약을 고친다", edit_project_summary),
    person("C19", "mixed", "루틴을 고치는 사이 봇이 이름을 바꾸고 쉬게 한다", edit_routine_clash),
    person("C20", "mixed", "고른 프로젝트가 목록에서 빠져도 고른 값이 남는다", edit_project_gone),
    person("C21", "mixed", "루틴 칸 하나가 충돌해도 다른 칸의 글이 남는다", edit_other_routines),
    person("C22", "mixed", "고치던 본문이 길어져 칸이 없어져도 친 글이 남는다", edit_field_gone),
    person("C23", "mixed", "이름을 친 채 쉬기를 눌렀는데 봇이 먼저 바꿨다", pause_while_typed),
    person("C24", "mixed", "봇이 뺀 루틴에 친 글이 새 칸과 섞이지 않는다", edit_removed_routine),
    person("C25", "mixed", "다른 칸을 저장해도 겹친 칸의 안내가 남는다", clash_stays),
    person("C2", "mixed", "사람이 인박스를 정리하는 동안 봇이 일을 넣는다", inbox_while_flooded),
    sc("C3", "mixed", "봇이 번호를 읽은 뒤 새 일이 끼어든다", number_shift),
    sc("C4", "mixed", "프로젝트 이름을 바꾸는 동안 옛 이름으로 남긴다", rename_race),
    sc("C5", "mixed", "프로젝트를 끝내는 동안 그 프로젝트에 남긴다", finish_race),
    sc("C6", "mixed", "일을 옮기는 동안 다른 봇이 영역을 잇는다", move_and_link),
    sc("C7", "mixed", "영역을 읽는 동안 프로젝트를 잇고 푼다", read_while_linking),
    sc("C8", "mixed", "영역을 지우는 동안 그 영역을 붙인다", purge_race),
    person("C9", "mixed", "사람이 끄는 동안 봇이 같은 카드를 옮긴다", board_race),
    sc("C10", "mixed", "틀을 고치는 동안 그 틀의 노트를 채운다", type_race),
    sc("C11", "mixed", "남기자마자 찾는다", search_after_write),
    sc("C12", "mixed", "등록 안 된 기기는 고치지 못하고 사람 기기는 고친다", devices),
    sc("D1", "fault", "응답을 받기 전에 끊고 같은 출처키로 다시 보낸다", cut_and_resend),
    sc("D2", "fault", "쓰는 중에 API 를 재시작한다", restart_during_writes),
    person("D3", "fault", "사람이 쓰는 중에 화면 서버를 재시작한다", restart_screen_under_person),
    sc("D4", "fault", "읽기 전용으로 바꿨다가 푼다", read_only_window),
    sc("D5", "fault", "쓰는 중에 시험 DB 연결을 끊는다", kill_during_writes),
    sc("D6", "fault", "쓰는 중에 덤프를 돌린다", dump_during_writes),
    sc("D7", "fault", "모델 서버 없이 쓰고 찾는다", no_models),
    allowing("D9", "fault", "모델 서버가 답 없이 멈춘 채로 찾는다", hung_models, &["R10"]),
    allowing("D8", "fault", "연결 잠금을 오래 쥔 동안 쓴다", links_lock_held, &["R10"]),
    sc("E", "day", "하루 흐름", day_flow),
    allowing("E4", "limit", "동시 요청을 늘려 한계를 찾는다", find_the_limit, &["R9", "R10"]),
    sc("W1", "work", "봇 셋이 한 프로젝트에서 일을 만들고 잡고 기록하고 끝낸다", work_round),
    sc("W2", "work", "잡은 세션이 죽으면 다른 봇이 넘겨받고, 죽은 세션은 더 쓰지 못한다", work_takeover),
    sc("W3", "work", "세션을 함께 쓰는 서브에이전트가 동시에 잡고 늘리고 기록한다", work_shared_session),
    sc("W4", "work", "같은 글로 다시 잡고 다시 올려도 상태가 바뀐다", work_same_words),
    sc("W5", "work", "머지된 PR 의 일은 끝나고, 닫힌 PR 의 일은 만료로 돌아가고, 재작업은 그대로다", work_settle),
];

pub fn stage_of(stage: &str) -> Vec<&'static Scenario> {
    SCENARIOS.iter().filter(|s| s.stage == stage).collect()
}

pub fn find(id: &str) -> Option<&'static Scenario> {
    SCENARIOS.iter().find(|s| s.id == id)
}

// ---- 값 꺼내기. 없으면 그 판을 멈춘다 ----

fn int(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| panic!("정수가 아님: {}", short(v)))
}

fn id(v: &Value) -> i64 {
    int(&v["id"])
}

fn ver(v: &Value) -> i64 {
    int(&v["version"])
}

fn short(v: &Value) -> String {
    v.to_string().chars().take(160).collect()
}

fn has(v: &Value, k: &str) -> bool {
    v.as_object().is_some_and(|o| o.contains_key(k))
}

/// 값의 참·거짓. 빈 것과 0 은 거짓이다.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn s_of(v: &Value) -> String {
    v.as_str().unwrap_or("").to_owned()
}

fn first(out: &Value) -> Value {
    out["items"][0].clone()
}

fn sorted_keys(m: &IndexMap<String, i64>) -> Vec<String> {
    let mut k: Vec<String> = m.keys().cloned().collect();
    k.sort();
    k
}

// ---- 단독 ----

/// 단독 단계의 대본. 같은 시드면 같은 자료를 낸다.
pub fn solo_script(sid: &str, rng: &mut Rng, s: &Seeded, n: usize) -> Vec<Value> {
    let (tasks, names, areas) = (&s.tasks, sorted_keys(&s.projects), sorted_keys(&s.areas));
    match sid {
        "A1" => {
            let shapes = [
                json!({}),
                json!({"project": rng.choice(&names)}),
                json!({"areas": [rng.choice(&areas)]}),
                json!({"project": rng.choice(&names), "areas": [rng.choice(&areas)]}),
            ];
            (0..n)
                .map(|i| {
                    let mut it = json!({"kind": "task", "title": format!("단독 남기기 {i}")});
                    it.as_object_mut().unwrap().extend(shapes[i % 4].as_object().unwrap().clone());
                    json!({"do": "capture", "items": [it]})
                })
                .collect()
        }
        "A2" => (0..n)
            .map(|i| {
                let t = rng.choice(tasks);
                let p = rng.choice(&names);
                let change = [
                    json!({"title": format!("단독 고침 {i}")}),
                    json!({"day": format!("2026-12-{:02}", i % 27 + 1)}),
                    json!({"project": p}),
                    json!({"tags": [format!("태그{i}")]}),
                ];
                json!({"do": "set", "id": t, "changes": change[i % 4]})
            })
            .collect(),
        "A3" => (0..n)
            .map(|_| {
                let t = rng.choice(tasks);
                json!({"do": "cycle", "id": t, "field": rng.choice(&["status", "drop", "assignee"])})
            })
            .collect(),
        "A4" => (0..n)
            .map(|i| {
                let it = match i % 3 {
                    0 => json!({"kind": "note", "title": format!("단독 메모 {i}"), "tags": ["메모"]}),
                    1 => {
                        json!({"kind": "note", "title": format!("단독 작업일지 {i}"), "tags": ["작업일지"], "project": rng.choice(&names)})
                    }
                    _ => json!({"kind": "event", "title": format!("단독 일정 {i}"), "day": format!("2026-12-{:02}", i % 27 + 1)}),
                };
                json!({"do": "capture", "items": [it]})
            })
            .collect(),
        "A5" => {
            let ids: Vec<i64> = s.projects.values().copied().collect();
            (0..n).map(|i| json!({"do": "project", "name": format!("단독 프로젝트 {i}"), "id": rng.choice(&ids), "alias": format!("단독 별칭 {i}")})).collect()
        }
        "A6" => {
            let pairs = [
                ("related", rng.choice(tasks), rng.choice(tasks)),
                ("area", rng.choice(tasks), s.areas[&rng.choice(&areas)]),
                ("area", s.projects[&rng.choice(&names)], s.areas[&rng.choice(&areas)]),
            ];
            (0..n).map(|i| pairs[i % 3]).map(|p| json!({"do": "link", "a": p.1, "b": p.2, "kind": p.0})).collect()
        }
        "A7" => (0..n).map(|i| json!({"do": "fill", "day": format!("2026-11-{:02}", i % 27 + 1), "cell": CELLS[i % 3]})).collect(),
        "A8" => {
            let reads = [
                ("today", json!({})),
                ("day", json!({"date": days_ago(0)})),
                ("period", json!({"lo": "2026-11-01", "hi": "2026-11-30"})),
                ("search", json!({"q": "할 일"})),
                ("project", json!({"id": s.areas[&areas[0]]})),
                ("projects", json!({"subkind": "area"})),
                ("item", json!({"id": rng.choice(tasks)})),
                ("resolve", json!({"name": names[0]})),
                ("activity", json!({})),
                ("board", json!({"id": s.projects[&names[0]]})),
            ];
            (0..n).map(|i| &reads[i % reads.len()]).map(|r| json!({"do": "read", "name": r.0, "args": r.1})).collect()
        }
        other => panic!("KeyError: {other}"),
    }
}

fn play(ctx: &Ctx, bot: &Bot, st: &Value) {
    match st["do"].as_str().unwrap_or("") {
        "capture" => drop(bot.capture(&st["items"], None, None)),
        "set" => {
            let i = id(st);
            bot.set(i, bot.version(i), &st["changes"]);
        }
        "cycle" => {
            let (i, field) = (id(st), s_of(&st["field"]));
            let v = bot.version(i);
            let (first, back) = match field.as_str() {
                "status" => (json!({"status": "done"}), json!({"status": "todo"})),
                "drop" => (json!({"status": "cancelled"}), json!({"status": "todo"})),
                _ => (json!({"assignee": bot.name}), json!({"assignee": ""})),
            };
            let out = bot.set(i, v, &first);
            ctx.expect(has(&out, "item"), format!("{field} 고치기가 실패했다 {}", short(&out)));
            bot.set(i, ver(&out["item"]), &back);
        }
        "project" => {
            let made = bot.project(&s_of(&st["name"]), "project", Some("진행중"), None);
            ctx.expect(has(&made, "project"), format!("프로젝트 만들기 실패 {}", short(&made)));
            bot.alias(id(st), &s_of(&st["alias"]));
        }
        "link" => {
            if st["a"] == st["b"] {
                return;
            }
            let out = bot.link(int(&st["a"]), int(&st["b"]), &s_of(&st["kind"]));
            ctx.expect(has(&out, "id"), format!("연결 실패 {}", short(&out)));
            bot.unlink(id(&out));
        }
        "fill" => {
            // 틀은 이미 있어도 매번 올린다
            bot.put_type(&daily_spec());
            let mut cells = json!({});
            cells[s_of(&st["cell"])] = json!("맑음");
            let out = bot.daily("날씨", &s_of(&st["day"]), &cells, None);
            ctx.expect(has(&out, "item"), format!("하루 노트 실패 {}", short(&out)));
        }
        "read" => drop(bot.read(&s_of(&st["name"]), &st["args"])),
        other => panic!("KeyError: {other}"),
    }
}

fn solo(ctx: &Ctx, sid: &str, routes: &[&str]) {
    let script = solo_script(sid, &mut lock(&ctx.rng), &ctx.world.seeded, 20);
    for (i, st) in script.iter().enumerate() {
        play(ctx, &ctx.bot_on("bot-01", routes[i % routes.len()]), st);
    }
}

fn routine_alone(ctx: &Ctx) {
    let bot = ctx.bot("bot-01");
    let added = bot.routine("add", None, json!({"name": "물 마시기", "days": [1, 2, 3, 4, 5, 6, 7]}));
    ctx.expect(has(&added, "routine"), format!("루틴 더하기 실패 {}", short(&added)));
    for i in 0..10 {
        let key = if has(&added, "routine") { s_of(&added["routine"]["key"]) } else { "r1".into() };
        let mut cells = json!({});
        cells[key] = json!(CHECKED);
        let out = bot.daily(ROUTINE, &days_ago(i), &cells, None);
        ctx.expect(has(&out, "item"), format!("루틴 체크 실패 {}", short(&out)));
    }
}

fn open_purge(owner: &Bot) {
    owner.call("purge-switch", "POST", "/purge-switch", json!({"actor": owner.name, "open": true}));
}

fn purge_alone(ctx: &Ctx) {
    let owner = ctx.bot(ctx.world.owner);
    open_purge(&owner);
    for i in 0..10 {
        let out = owner.capture(&json!([{"kind": "note", "title": format!("지울 메모 {i}")}]), None, None);
        let key = ctx.ledger.last().key;
        let got = owner.purge(int(&out["document_id"]), true, key.as_deref());
        ctx.expect(got["applied"] == true, format!("지우기 실패 {}", short(&got)));
    }
}

// ---- 같은 기능 겹침 ----

const ROUNDS: usize = 5;

fn statuses(acts: &[Act]) -> Vec<String> {
    let mut v: Vec<String> = acts.iter().map(|a| a.status.to_string()).collect();
    v.sort();
    v
}

fn want(head: &[&str], rest: &str, n: usize) -> Vec<String> {
    let mut v: Vec<String> = head.iter().map(|s| (*s).to_owned()).collect();
    v.extend(std::iter::repeat_n(rest.to_owned(), n));
    v.sort();
    v
}

/// 모두 같은 순간에 출발시키고 그 판에 생긴 장부 줄을 돌려준다.
fn race<'s, T: Send>(ctx: &Ctx, jobs: Vec<Job<'s, T>>) -> Vec<Act> {
    let n = ctx.ledger.len();
    together(jobs);
    ctx.ledger.since(n)
}

fn fresh_task(ctx: &Ctx, title: &str) -> Value {
    first(&ctx.bot("bot-01").capture(&json!([{"kind": "task", "title": title}]), None, None))
}

fn crew<'a>(ctx: &Ctx<'a>, n: usize) -> Vec<Arc<Bot<'a>>> {
    (1..=n).map(|i| ctx.bot(&format!("bot-{i:02}"))).collect()
}

fn item(ctx: &Ctx, i: i64) -> Value {
    ctx.bot("bot-09").read("item", &json!({"id": i}))
}

fn same_task(ctx: &Ctx) {
    let bots = crew(ctx, 6);
    for r in 0..ROUNDS {
        let t = fresh_task(ctx, &format!("경쟁 {r}"));
        let (ti, tv) = (id(&t), ver(&t));
        let acts = race(ctx, bots.iter().map(|b| job(move || b.set(ti, tv, &json!({"title": format!("{} 승리", b.name)})))).collect());
        ctx.expect(statuses(&acts) == want(&["200"], "409", 5), format!("B1 결과가 다르다 {:?}", statuses(&acts)));
        let won = acts.iter().find(|a| a.status == St::Code(200));
        let now = ctx.bot("bot-01").read("item", &json!({"id": ti}));
        ctx.expect(
            won.is_some_and(|w| now["title"] == json!(format!("{} 승리", w.actor)) && now["version"] == json!(tv + 1)),
            format!("B1 이긴 값이 다르다 {}", now["title"]),
        );
    }
}

fn same_key(ctx: &Ctx) {
    let bot = ctx.bot("bot-01");
    for r in 0..ROUNDS {
        let key = format!("B2:{r}");
        let items = json!([{"kind": "task", "title": format!("재전송 {r}")}]);
        let acts = race(ctx, (0..6).map(|_| job(|| bot.capture(&items, Some(&key), None))).collect());
        ctx.expect(statuses(&acts) == want(&["201"], "200", 5), format!("B2 결과가 다르다 {:?}", statuses(&acts)));
        let n = ctx.world.scalar(&format!(
            "select count(*) from core.items where document_id in (select id from core.documents where source_key = '{key}')"
        ));
        ctx.expect(n == "1", format!("B2 항목이 {n}개다"));
    }
}

fn same_claim(ctx: &Ctx) {
    let bots = crew(ctx, 6);
    for r in 0..ROUNDS {
        let t = fresh_task(ctx, &format!("담당 {r}"));
        let (ti, tv) = (id(&t), ver(&t));
        let acts = race(ctx, bots.iter().map(|b| job(move || b.set(ti, tv, &json!({"assignee": b.name})))).collect());
        let wins: Vec<&Act> = acts.iter().filter(|a| a.status == St::Code(200)).collect();
        let now = ctx.bot("bot-01").read("item", &json!({"id": ti}));
        ctx.expect(
            wins.len() == 1 && now["assignee"] == json!(wins[0].actor),
            format!("B3 담당이 다르다 {:?} {}", statuses(&acts), now["assignee"]),
        );
    }
}

fn same_link(ctx: &Ctx) {
    let (bots, area) = (crew(ctx, 6), ctx.world.seeded.areas["건강"]);
    for r in 0..ROUNDS {
        let ti = id(&fresh_task(ctx, &format!("영역 경쟁 {r}")));
        let acts = race(ctx, bots.iter().map(|b| job(move || b.link(ti, area, "area"))).collect());
        let ids: BTreeSet<String> = acts.iter().map(|a| a.result.get("link").map_or("None".into(), Value::to_string)).collect();
        ctx.expect(
            statuses(&acts) == want(&[], "200", 6) && ids.len() == 1,
            format!("B4 잇기 결과가 다르다 {:?} {ids:?}", statuses(&acts)),
        );
        let link: i64 = ids.iter().next().and_then(|s| s.parse().ok()).unwrap_or_else(|| panic!("B4 연결 번호가 없다 {ids:?}"));
        let acts = race(ctx, bots.iter().map(|b| job(move || b.unlink(link))).collect());
        ctx.expect(acts.iter().all(|a| matches!(a.status, St::Code(c) if c < 500)), format!("B4 떼기 결과가 다르다 {:?}", statuses(&acts)));
        ctx.expect(ctx.bot("bot-01").read("item", &json!({"id": ti}))["areas"] == json!([]), "B4 떼고도 영역이 남았다");
    }
}

fn same_daily(ctx: &Ctx) {
    let bots = crew(ctx, 6);
    bots[0].put_type(&daily_spec());
    let kind = "날씨";
    for r in 0..ROUNDS {
        let day = days_ago(r as i64 + 1);
        let cells = ["오전", "오후", "밤", "오전", "오후", "밤"];
        let d = &day;
        let acts = race(
            ctx,
            bots.iter()
                .zip(cells)
                .map(|(b, c)| {
                    job(move || {
                        let mut set = json!({});
                        set[c] = json!(format!("{} {c}", b.name));
                        b.daily(kind, d, &set, None)
                    })
                })
                .collect(),
        );
        ctx.expect(acts.iter().all(|a| matches!(a.status, St::Code(200 | 201))), format!("B5 결과가 다르다 {:?}", statuses(&acts)));
        let rows = ctx.world.rows(&format!(
            "select i.props from core.items i join core.documents d on d.id = i.document_id where d.source_key like 'daily:{day}:%' and i.type = '{kind}'"
        ));
        ctx.expect(rows.len() == 1 && cells.iter().all(|c| truthy(&rows[0]["props"][*c])), format!("B5 잃은 칸이 있다 {rows:?}"));
    }
}

fn routine_version(ctx: &Ctx) -> i64 {
    ctx.world.scalar("select version from core.types where name = '루틴'").parse().unwrap()
}

fn same_routine(ctx: &Ctx) {
    let bots = crew(ctx, 4);
    let made = bots[0].routine("add", None, json!({"name": "스트레칭", "days": [1, 2, 3]}));
    let key = made["routine"]["key"].clone();
    for r in 0..ROUNDS {
        let v = routine_version(ctx);
        let key = &key;
        let acts = race(
            ctx,
            bots.iter()
                .enumerate()
                .map(|(i, b)| job(move || b.routine("set", Some(v), json!({"key": key, "new_name": format!("스트레칭 {r} {i}")}))))
                .collect(),
        );
        ctx.expect(statuses(&acts) == want(&["200"], "409", 3), format!("B6 결과가 다르다 {:?}", statuses(&acts)));
    }
}

fn same_name(ctx: &Ctx) {
    let bots = crew(ctx, 4);
    let ids: Vec<i64> = ctx.world.seeded.projects.values().copied().collect();
    for r in 0..ROUNDS {
        let acts = race(ctx, bots.iter().map(|b| job(move || b.project(&format!("경쟁 프로젝트 {r}"), "project", None, None))).collect());
        ctx.expect(statuses(&acts) == want(&["201"], "409", 3), format!("B7 이름 결과가 다르다 {:?}", statuses(&acts)));
        let ids = &ids;
        let acts = race(ctx, bots.iter().enumerate().map(|(i, b)| job(move || b.alias(ids[i], &format!("경쟁 별칭 {r}")))).collect());
        ctx.expect(statuses(&acts) == want(&["200"], "409", 3), format!("B7 별칭 결과가 다르다 {:?}", statuses(&acts)));
    }
}

fn same_parent(ctx: &Ctx) {
    let bots = crew(ctx, 2);
    let (a, b) = (&bots[0], &bots[1]);
    for r in 0..ROUNDS {
        let x = id(&a.project(&format!("묶음 {r} 가"), "project", None, None)["project"]);
        let y = id(&a.project(&format!("묶음 {r} 나"), "project", None, None)["project"]);
        let acts = race(ctx, vec![job(move || a.adopt(x, y)), job(move || b.adopt(y, x))]);
        let n = ctx.world.scalar(&format!("select count(*) from core.links where kind = 'parent' and from_id in ({x}, {y})"));
        ctx.expect(
            n == "1" && statuses(&acts) == ["200", "409"],
            format!("B8 고리가 생겼거나 결과가 다르다 {:?} 연결 {n}", statuses(&acts)),
        );
    }
}

fn same_type(ctx: &Ctx) {
    let bots = crew(ctx, 4);
    let mut spec = daily_spec();
    spec["name"] = json!("경쟁 틀");
    bots[0].put_type(&spec);
    for r in 0..ROUNDS {
        let v: i64 = ctx.world.scalar("select version from core.types where name = '경쟁 틀'").parse().unwrap();
        let sp = &spec;
        let acts = race(
            ctx,
            bots.iter()
                .enumerate()
                .map(|(i, b)| {
                    job(move || {
                        let mut s = sp.clone();
                        s["expected_version"] = json!(v);
                        s["props"].as_array_mut().unwrap().push(prop(&format!("칸 {r} {i}")));
                        b.put_type(&s)
                    })
                })
                .collect(),
        );
        ctx.expect(statuses(&acts) == want(&["200"], "409", 3), format!("B9 결과가 다르다 {:?}", statuses(&acts)));
        let props: Vec<Value> = ctx
            .world
            .rows("select jsonb_array_elements(props) as p from core.types where name = '경쟁 틀'")
            .iter()
            .map(|x| x["p"].clone())
            .collect();
        spec["props"] = json!(props);
    }
}

fn count(ctx: &Ctx, sql: &str) -> i64 {
    ctx.world.scalar(sql).parse().unwrap()
}

fn same_purge(ctx: &Ctx) {
    let owner = ctx.bot(ctx.world.owner);
    open_purge(&owner);
    for r in 0..ROUNDS {
        let out = owner.capture(&json!([{"kind": "note", "title": format!("동시에 지울 메모 {r}")}]), None, None);
        let (key, doc) = (ctx.ledger.last().key, int(&out["document_id"]));
        let before = count(ctx, "select count(*) from core.purges");
        let (o, k) = (&owner, &key);
        let acts = race(ctx, (0..4).map(|_| job(move || o.purge(doc, true, k.as_deref()))).collect());
        let after = count(ctx, "select count(*) from core.purges");
        ctx.expect(
            after - before == 1 && statuses(&acts) == want(&["200"], "404", 3),
            format!("B10 결과가 다르다 {:?} 지운 기록 {}", statuses(&acts), after - before),
        );
    }
}

// ---- 사람 ----

fn board_alone(ctx: &Ctx) {
    let (s, bot, p) = (&ctx.world.seeded, ctx.bot("bot-01"), ctx.person("desktop"));
    let (client, child) = (s.clients["거래처 01"], s.projects["프로젝트 01"]);
    let t = first(&bot.capture(
        &json!([{"kind": "task", "title": "판에서 옮길 일", "project": "프로젝트 01", "day": "2026-01-01"}]),
        None,
        None,
    ));
    p.run("open", json!({"path": format!("/canvas/{client}")}));
    let got = p.run("drag", json!({"from": format!("[data-card=\"{}\"]", id(&t)), "to": "[data-sec=\"own\"]"}));
    ctx.expect(got["code"] == 200 && item(ctx, id(&t))["project_id"] == json!(client), format!("판에서 옮기지 못했다 {got} {child}"));
}

fn quick_add(ctx: &Ctx) {
    let p = ctx.person("desktop");
    p.run("open", json!({"path": "/tasks"}));
    let hints = p.run("keys", json!({"text": "보험 @건"}));
    ctx.expect(hints["hints"] == json!(["@건강"]), format!("후보가 다르다 {hints}"));
    let filled = p.run("tab", json!({}));
    ctx.expect(filled["value"] == "보험 @건강 ", format!("Tab 완성이 다르다 {filled}"));
    let plus = p.run("keys", json!({"text": "보험 +프로젝트 0"}));
    let hs = plus["hints"].as_array().cloned().unwrap_or_default();
    ctx.expect(
        !hs.is_empty() && hs.iter().all(|h| h.as_str().is_some_and(|h| h.starts_with('+') && h.contains("프로젝트 0"))),
        format!("+ 후보가 다르다 {plus}"),
    );
    let got = p.run("add", json!({"text": "화면에서 넣은 일 @건강 @가족 @모르는사람"}));
    ctx.expect(got["code"] == 200, format!("더하기 실패 {got}"));
    let row = ctx.world.rows("select id, title from core.items where title like '화면에서 넣은 일%'");
    ctx.expect(row.len() == 1 && s_of(&row[0]["title"]).contains("@모르는사람"), format!("제목이 다르다 {row:?}"));
    let two = !row.is_empty() && item(ctx, id(&row[0]))["areas"].as_array().map_or(0, Vec::len) == 2;
    ctx.expect(two, "영역 둘이 붙지 않았다");
}

fn core_task(w: &World, title: &str, key: &str, project: Option<&str>) -> i64 {
    let mut it = json!({"kind": "task", "title": title});
    if let Some(p) = project {
        it["project"] = json!(p);
    }
    id(&first(&w.capture(&json!([it]), key, "원문", "mybot")))
}

fn purge_on_screen(ctx: &Ctx) {
    let (w, p) = (ctx.world, ctx.person("desktop"));
    w.seed_projects("지울 프로젝트");
    let inside: Vec<i64> =
        (0..3).map(|i| core_task(w, &format!("안의 일 {i}"), &format!("a12-{}-{i}", ctx.seed), Some("지울 프로젝트"))).collect();
    let stay = core_task(w, "남을 일", &format!("a12-{}-stay", ctx.seed), None);
    let pid: i64 = w.scalar("select id from core.items where title = '지울 프로젝트'").parse().unwrap();
    p.run("open", json!({"path": format!("/project/{pid}")}));
    let asked = p.run("wipe", json!({"key": "purge"}));
    ctx.expect(asked["code"] == 200 && s_of(&asked["asked"]).contains("안에 항목이 3개"), format!("미리 보기가 다르다 {asked}"));
    ctx.expect(w.scalar(&format!("select count(*) from core.items where id = {pid}")) == "1", "미리 보기에서 지워졌다");
    let done = p.run("wipe", json!({"key": "all", "leaves": "/projects"}));
    ctx.expect(done["code"] == 200, format!("지우기 실패 {done}"));
    let ids: Vec<String> = std::iter::once(pid).chain(inside).map(|i| i.to_string()).collect();
    ctx.expect(w.scalar(&format!("select count(*) from core.items where id in ({})", ids.join(","))) == "0", "프로젝트나 안의 일이 남았다");
    ctx.expect(w.scalar(&format!("select count(*) from core.items where id = {stay}")) == "1", "밖의 일까지 지워졌다");
    let one = core_task(w, "하나만 지울 일", &format!("a12-{}-one", ctx.seed), None);
    p.run("open", json!({"path": format!("/item/{one}")}));
    p.run("wipe", json!({"key": "purge"}));
    let done = p.run("wipe", json!({"key": "yes", "leaves": "/tasks"}));
    ctx.expect(
        done["code"] == 200 && w.scalar(&format!("select count(*) from core.items where id = {one}")) == "0",
        format!("할 일이 남았다 {done}"),
    );
}

fn clear_on_screen(ctx: &Ctx) {
    let (w, p) = (ctx.world, ctx.person("desktop"));
    let t = first(&w.capture(
        &json!([{"kind": "task", "title": "고친 일", "day": "2026-11-01"}]),
        &format!("a13-{}", ctx.seed),
        "원문",
        "mybot",
    ));
    let mut v = ver(&t);
    for change in
        [json!({"title": "둘째 제목"}), json!({"body": "옛 본문 표지"}), json!({"day": "2026-11-02"}), json!({"title": "셋째 제목"})]
    {
        v = ver(&w.update(id(&t), v, &change, "mybot")["item"]);
    }
    let before = item(ctx, id(&t));
    p.run("open", json!({"path": format!("/item/{}", id(&t))}));
    let asked = p.run("wipe", json!({"key": "clear"}));
    ctx.expect(s_of(&asked["asked"]).contains("옛 변경 기록"), format!("미리 보기가 다르다 {asked}"));
    let done = p.run("wipe", json!({"key": "yes"}));
    ctx.expect(done["code"] == 200 && s_of(&done["asked"]).contains("지웠어요"), format!("지우기 실패 {done}"));
    let after = item(ctx, id(&t));
    let keys = ["title", "body", "status", "day", "version"];
    ctx.expect(keys.iter().all(|k| after[*k] == before[*k]), format!("지금 값이 바뀌었다 {after}"));
    let log = w.scalar(&format!("select coalesce(string_agg(changes::text, ' '), '') from core.item_events where item_id = {}", id(&t)));
    ctx.expect(!log.contains("옛 본문 표지"), "옛 본문이 기록에 남았다");
}

fn edit_under_person(ctx: &Ctx) {
    let (bot, p) = (ctx.bot("bot-01"), ctx.person("desktop"));
    let t = first(&bot.capture(&json!([{"kind": "task", "title": "겹쳐 고칠 일", "day": days_ago(0)}]), None, None));
    p.run("open", json!({"path": "/inbox"}));
    p.run("openRow", json!({"id": id(&t)}));
    p.run("fill", json!({"field": "title", "text": "사람이 친 제목"}));
    p.run("fill", json!({"field": "body", "text": "사람이 길게 친 본문"}));
    bot.set(id(&t), ver(&t), &json!({"title": "봇이 바꾼 제목"}));
    let saved = p.run("save", json!({}));
    ctx.expect(saved["code"] == 409 && truthy(&saved["said"]), format!("충돌 안내가 없다 {saved}"));
    ctx.expect(item(ctx, id(&t))["title"] == "봇이 바꾼 제목", "봇의 변경이 덮였다");
    let left = p.peek("value", json!({"field": "body"}));
    if left["value"] != "사람이 길게 친 본문" {
        p.lost_text(&format!("충돌 뒤 본문 칸이 「{}」가 됐다", s_of(&left["value"])));
    }
    ctx.expect(p.peek("value", json!({"field": "title"}))["value"] == "사람이 친 제목", "충돌 뒤 사람이 친 제목이 사라졌다");
    ctx.expect(s_of(&saved["said"]).contains("봇이 바꾼 제목"), format!("겹친 칸의 지금 값을 보여 주지 않는다 {saved}"));
}

fn edit_other_field(ctx: &Ctx) {
    let (bot, p, later) = (ctx.bot("bot-01"), ctx.person("desktop"), days_ago(-1));
    let t = first(&bot.capture(&json!([{"kind": "task", "title": "칸이 다른 일", "day": days_ago(0)}]), None, None));
    p.run("open", json!({"path": "/inbox"}));
    p.run("openRow", json!({"id": id(&t)}));
    p.run("fill", json!({"field": "body", "text": "사람이 친 본문"}));
    bot.set(id(&t), ver(&t), &json!({"day": later}));
    ctx.expect(p.run("save", json!({}))["code"] == 409, "충돌이 나지 않았다");
    let left: IndexMap<&str, Value> = ["day", "body"].iter().map(|f| (*f, p.peek("value", json!({"field": f}))["value"].clone())).collect();
    ctx.expect(
        left["day"] == json!(later) && left["body"] == "사람이 친 본문",
        format!("안 고친 칸은 지금 값, 고친 칸은 친 글이어야 한다 {left:?}"),
    );
    ctx.expect(p.run("save", json!({}))["code"] == 200, "다시 저장하지 못했다");
    let now = item(ctx, id(&t));
    ctx.expect(now["day"] == json!(later) && now["body"] == "사람이 친 본문", format!("봇과 사람의 변경이 함께 남아야 한다 {now}"));
}

fn edit_item_page(ctx: &Ctx) {
    let (bot, p, form) = (ctx.bot("bot-01"), ctx.person("desktop"), "form.iedit");
    let t = first(&bot.capture(&json!([{"kind": "task", "title": "페이지에서 고칠 일"}]), None, None));
    p.run("open", json!({"path": format!("/item/{}", id(&t))}));
    p.run("live", json!({"form": form, "name": "body"}));
    p.run("typeAt", json!({"selector": format!("{form} [name=body]"), "text": "일 페이지에서 친 본문"}));
    bot.set(id(&t), ver(&t), &json!({"title": "봇이 고친 제목"}));
    ctx.expect(
        p.run("leave", json!({"form": form, "name": "body"}))["codes"] == json!([409, 200]),
        "다른 칸을 바꾼 봇과 겹쳤는데 다시 보내지 않았다",
    );
    let now = item(ctx, id(&t));
    ctx.expect(
        now["title"] == "봇이 고친 제목" && now["body"] == "일 페이지에서 친 본문",
        format!("봇과 사람의 변경이 함께 남아야 한다 {now}"),
    );
}

fn routine_form(key: &Value) -> String {
    format!("form.routine[data-key=\"{}\"]", s_of(key))
}

fn edit_routine(ctx: &Ctx) {
    let (bot, p) = (ctx.bot("bot-01"), ctx.person("desktop"));
    let made = bot.routine("add", None, json!({"name": "겹쳐 고칠 루틴", "days": [1, 2]}));
    let form = routine_form(&made["routine"]["key"]);
    p.run("open", json!({"path": "/routines"}));
    p.run("typeAt", json!({"selector": format!("{form} input"), "text": "사람이 친 이름"}));
    bot.routine("add", None, json!({"name": "봇이 더한 루틴", "days": [3]}));
    ctx.expect(p.run("saveAt", json!({"selector": format!("{form} .save")}))["code"] == 409, "충돌이 나지 않았다");
    let left = p.peek("valueAt", json!({"selector": format!("{form} input")}))["value"].clone();
    if left != "사람이 친 이름" {
        p.lost_text(&format!("충돌 뒤 이름 칸이 「{}」가 됐다", s_of(&left)));
    }
    ctx.expect(p.run("saveAt", json!({"selector": format!("{form} .save")}))["code"] == 200, "다시 저장하지 못했다");
    let names: BTreeSet<String> =
        ctx.world.get("/routines")["routines"].as_array().into_iter().flatten().map(|r| s_of(&r["label"])).collect();
    ctx.expect(
        names.contains("사람이 친 이름") && names.contains("봇이 더한 루틴"),
        format!("봇과 사람의 변경이 함께 남아야 한다 {names:?}"),
    );
}

fn edit_title_only(ctx: &Ctx) {
    let (bot, p) = (ctx.bot("bot-01"), ctx.person("desktop"));
    let t = first(&bot.capture(&json!([{"kind": "task", "title": "다듬기 일", "body": "처음 본문\n"}]), None, None));
    p.run("open", json!({"path": "/inbox"}));
    p.run("openRow", json!({"id": id(&t)}));
    p.run("fill", json!({"field": "title", "text": "사람이 고친 제목"}));
    bot.set(id(&t), ver(&t), &json!({"body": "봇이 새로 쓴 본문"}));
    ctx.expect(p.run("save", json!({}))["code"] == 409, "충돌이 나지 않았다");
    ctx.expect(p.peek("value", json!({"field": "body"}))["value"] == "봇이 새로 쓴 본문", "안 고친 본문이 지금 값이 아니다");
    ctx.expect(p.run("save", json!({}))["code"] == 200, "다시 저장하지 못했다");
    let now = item(ctx, id(&t));
    ctx.expect(now["title"] == "사람이 고친 제목" && now["body"] == "봇이 새로 쓴 본문", format!("봇의 본문이 덮였다 {now}"));
}

fn edit_long_body(ctx: &Ctx) {
    let (bot, p) = (ctx.bot("bot-01"), ctx.person("desktop"));
    let body: String = "가나다라마바사 ".repeat(3000).chars().take(20000).collect();
    let t = first(&bot.capture(&json!([{"kind": "task", "title": "긴 일", "body": body}]), None, None));
    let parts = item(ctx, id(&t))["body_parts"].clone();
    p.run("open", json!({"path": "/inbox"}));
    p.run("openRow", json!({"id": id(&t)}));
    p.run("fill", json!({"field": "title", "text": "사람이 고친 제목"}));
    bot.set(id(&t), ver(&t), &json!({"day": days_ago(0)}));
    ctx.expect(p.run("save", json!({}))["code"] == 409, "충돌이 나지 않았다");
    ctx.expect(p.run("save", json!({}))["code"] == 200, "다시 저장하지 못했다");
    let now = item(ctx, id(&t));
    ctx.expect(
        now["title"] == "사람이 고친 제목" && now["body_parts"] == parts && parts.as_i64().unwrap_or(0) > 1,
        format!("긴 본문이 잘렸다 {}쪽", now["body_parts"]),
    );
}

fn edit_project_summary(ctx: &Ctx) {
    let (bot, p, form) = (ctx.bot("bot-01"), ctx.person("desktop"), "form.pedit");
    let made = bot.project("겹쳐 고칠 프로젝트", "project", None, None)["project"].clone();
    let mi = id(&made);
    p.run("open", json!({"path": format!("/project/{mi}")}));
    let choices = p.run("count", json!({"selector": format!("{form} [name=status] option")}))["count"].clone();
    p.run("live", json!({"form": form, "name": "summary"}));
    p.run("typeAt", json!({"selector": format!("{form} [name=summary]"), "text": "사람이 친 요약"}));
    bot.set(mi, bot.version(mi), &json!({"body": "봇이 쓴 요약"}));
    ctx.expect(p.run("leave", json!({"form": form, "name": "summary"}))["codes"] == json!([409]), "충돌이 나지 않았다");
    let left = p.peek("valueAt", json!({"selector": format!("{form} [name=summary]")}))["value"].clone();
    if left != "사람이 친 요약" {
        p.lost_text(&format!("충돌 뒤 요약 칸이 「{}」가 됐다", s_of(&left)));
    }
    let clash = p.peek("text", json!({"selector": format!("{form} .clash")}));
    ctx.expect(s_of(&clash["text"]).contains("봇이 쓴 요약"), "겹친 칸의 지금 값을 보여 주지 않는다");
    ctx.expect(p.run("leave", json!({"form": form, "name": "summary"}))["codes"] == json!([]), "확인 없이 봇의 글을 덮었다");
    ctx.expect(
        p.run("leave", json!({"form": form, "name": "summary", "enter": true}))["codes"] == json!([200]),
        "Enter 로 다시 저장하지 못했다",
    );
    ctx.expect(item(ctx, mi)["body"] == "사람이 친 요약", "요약이 저장되지 않았다");
    p.run("live", json!({"form": form, "name": "status"}));
    ctx.expect(p.run("leave", json!({"form": form, "name": "status", "pick": "보류"}))["codes"] == json!([200]), "상태를 고르지 못했다");
    ctx.expect(p.run("count", json!({"selector": format!("{form} [name=status] option")}))["count"] == choices, "상태 선택지가 늘었다");
}

fn routine_key(bot: &Bot, name: &str, days: Value) -> Value {
    bot.routine("add", None, json!({"name": name, "days": days}))["routine"]["key"].clone()
}

fn edit_routine_clash(ctx: &Ctx) {
    let (bot, p) = (ctx.bot("bot-01"), ctx.person("desktop"));
    let (one, two) = (routine_key(&bot, "겹칠 이름", json!([1, 2])), routine_key(&bot, "겹칠 쉼", json!([1, 2])));
    let (named, days) = (routine_form(&one), routine_form(&two));
    p.run("open", json!({"path": "/routines"}));
    p.run("typeAt", json!({"selector": format!("{named} input"), "text": "사람 이름"}));
    bot.routine("set", Some(routine_version(ctx)), json!({"key": one, "new_name": "봇 이름"}));
    ctx.expect(p.run("saveAt", json!({"selector": format!("{named} .save")}))["code"] == 409, "충돌이 나지 않았다");
    let clash = p.peek("text", json!({"selector": format!("{named} .clash")}));
    ctx.expect(s_of(&clash["text"]).contains("봇 이름"), "봇이 바꾼 이름을 보여 주지 않는다");
    ctx.expect(p.peek("valueAt", json!({"selector": format!("{named} input")}))["value"] == "사람 이름", "친 이름이 사라졌다");
    p.run("reload", json!({}));
    p.run("click", json!({"selector": format!("{days} [data-d=\"4\"]")}));
    bot.routine("pause", Some(routine_version(ctx)), json!({"key": two}));
    ctx.expect(p.run("saveAt", json!({"selector": format!("{days} .save")}))["code"] == 409, "충돌이 나지 않았다");
    let clash = p.peek("text", json!({"selector": format!("{days} .clash")}));
    ctx.expect(s_of(&clash["text"]).contains('쉼'), "봇이 쉬게 한 것을 보여 주지 않는다");
}

fn edit_project_gone(ctx: &Ctx) {
    let (bot, p, form) = (ctx.bot("bot-01"), ctx.person("desktop"), "form.iedit");
    let was = id(&bot.project("원래 프로젝트", "project", Some("진행중"), None)["project"]);
    let picked = id(&bot.project("고를 프로젝트", "project", Some("진행중"), None)["project"]);
    let t = first(&bot.capture(&json!([{"kind": "task", "title": "옮길 일", "project_id": was}]), None, None));
    p.run("open", json!({"path": format!("/item/{}", id(&t))}));
    bot.set(picked, bot.version(picked), &json!({"status": "완료"}));
    bot.set(id(&t), ver(&t), &json!({"title": "봇이 고친 제목"}));
    p.run("live", json!({"form": form, "name": "project_id"}));
    ctx.expect(
        p.run("leave", json!({"form": form, "name": "project_id", "pick": picked.to_string()}))["codes"] == json!([409, 200]),
        "다른 칸을 바꾼 봇과 겹쳤는데 다시 보내지 않았다",
    );
    ctx.expect(item(ctx, id(&t))["project_id"] == json!(picked), "일이 프로젝트에서 떨어졌다");
}

fn edit_other_routines(ctx: &Ctx) {
    let (bot, p) = (ctx.bot("bot-01"), ctx.person("desktop"));
    let (one, two) = (routine_key(&bot, "첫째 칸", json!([1])), routine_key(&bot, "둘째 칸", json!([1])));
    let (first_, second) = (routine_form(&one), routine_form(&two));
    p.run("open", json!({"path": "/routines"}));
    p.run("typeAt", json!({"selector": format!("{second} input"), "text": "둘째에 친 이름"}));
    p.run("typeAt", json!({"selector": "form.routine.new input", "text": "새 칸에 친 이름"}));
    p.run("typeAt", json!({"selector": format!("{first_} input"), "text": "첫째에 친 이름"}));
    bot.routine("add", None, json!({"name": "봇이 더한 칸", "days": [3]}));
    ctx.expect(p.run("saveAt", json!({"selector": format!("{first_} .save")}))["code"] == 409, "충돌이 나지 않았다");
    let forms = [first_.clone(), second.clone(), "form.routine.new".to_owned()];
    let left: Vec<Value> = forms.iter().map(|s| p.peek("valueAt", json!({"selector": format!("{s} input")}))["value"].clone()).collect();
    if left != [json!("첫째에 친 이름"), json!("둘째에 친 이름"), json!("새 칸에 친 이름")] {
        p.lost_text(&format!("충돌 뒤 칸의 글이 사라졌다 {left:?}"));
    }
    ctx.expect(p.run("saveAt", json!({"selector": format!("{second} .save")}))["code"] == 200, "다른 칸을 저장하지 못했다");
}

fn edit_field_gone(ctx: &Ctx) {
    let (bot, p, form) = (ctx.bot("bot-01"), ctx.person("desktop"), "form.iedit");
    let t = first(&bot.capture(&json!([{"kind": "task", "title": "길어질 일"}]), None, None));
    p.run("open", json!({"path": format!("/item/{}", id(&t))}));
    p.run("live", json!({"form": form, "name": "body"}));
    p.run("typeAt", json!({"selector": format!("{form} [name=body]"), "text": "칸이 없어질 글"}));
    bot.set(id(&t), ver(&t), &json!({"body": "봇이 쓴 긴 글 ".repeat(1500)}));
    ctx.expect(p.run("leave", json!({"form": form, "name": "body"}))["codes"] == json!([409]), "충돌이 나지 않았다");
    let left = p.peek("valueAt", json!({"selector": format!("{form} [name=body]")}))["value"].clone();
    if left != "칸이 없어질 글" {
        p.lost_text(&format!("칸이 없어진 뒤 친 글이 「{}」가 됐다", s_of(&left)));
    }
    ctx.expect(p.run("leave", json!({"form": form, "name": "body", "enter": true}))["codes"] == json!([]), "긴 본문을 덮었다");
    let now = item(ctx, id(&t));
    ctx.expect(now["body_parts"].as_i64().unwrap_or(0) > 1 || s_of(&now["body"]).contains("봇이 쓴 긴 글"), "봇의 긴 글이 사라졌다");
}

fn pause_while_typed(ctx: &Ctx) {
    let (bot, p) = (ctx.bot("bot-01"), ctx.person("desktop"));
    let form = routine_form(&routine_key(&bot, "쉬기 칸", json!([1])));
    p.run("open", json!({"path": "/routines"}));
    p.run("typeAt", json!({"selector": format!("{form} input"), "text": "쉬기 전 친 이름"}));
    bot.routine("add", None, json!({"name": "먼저 더한 칸", "days": [2]}));
    ctx.expect(p.run("saveAt", json!({"selector": format!("{form} [data-act=pause]")}))["code"] == 409, "충돌이 나지 않았다");
    let left = p.peek("valueAt", json!({"selector": format!("{form} input")}))["value"].clone();
    if left != "쉬기 전 친 이름" {
        p.lost_text(&format!("충돌 뒤 이름 칸이 「{}」가 됐다", s_of(&left)));
    }
}

fn edit_removed_routine(ctx: &Ctx) {
    let (bot, p) = (ctx.bot("bot-01"), ctx.person("desktop"));
    let (one, two) = (routine_key(&bot, "남을 칸", json!([1])), routine_key(&bot, "빠질 칸", json!([1])));
    let version = routine_version(ctx);
    let (first_, second, new) = (routine_form(&one), routine_form(&two), "form.routine.new");
    p.run("open", json!({"path": "/routines"}));
    p.run("typeAt", json!({"selector": format!("{second} input"), "text": "빠질 칸에 친 글"}));
    p.run("click", json!({"selector": format!("{second} [data-d=\"3\"]")}));
    p.run("typeAt", json!({"selector": format!("{new} input"), "text": "새 칸에 친 글"}));
    bot.routine("remove", Some(version), json!({"key": two}));
    ctx.expect(p.run("saveAt", json!({"selector": format!("{first_} [data-act=pause]")}))["code"] == 409, "충돌이 나지 않았다");
    let left = p.peek("valueAt", json!({"selector": format!("{new} [name=left]")}))["value"].clone();
    if left != "빠질 칸에 친 글" {
        p.lost_text(&format!("뺀 루틴에 친 글이 「{}」가 됐다", s_of(&left)));
    }
    ctx.expect(p.peek("valueAt", json!({"selector": format!("{new} input")}))["value"] == "새 칸에 친 글", "새 칸의 글이 바뀌었다");
    let pressed = p.run("count", json!({"selector": format!("{new} [data-d][aria-pressed=\"true\"]")}))["count"].clone();
    ctx.expect(pressed == 0, format!("치지 않은 요일이 새 칸에 눌렸다 {pressed}"));
}

fn clash_stays(ctx: &Ctx) {
    let (bot, p) = (ctx.bot("bot-01"), ctx.person("desktop"));
    let (one, two) = (routine_key(&bot, "먼저 저장할 칸", json!([1])), routine_key(&bot, "겹친 칸", json!([1])));
    let version = routine_version(ctx);
    let (first_, second) = (routine_form(&one), routine_form(&two));
    p.run("open", json!({"path": "/routines"}));
    p.run("typeAt", json!({"selector": format!("{second} input"), "text": "사람이 친 이름"}));
    bot.routine("set", Some(version), json!({"key": two, "new_name": "봇이 바꾼 이름"}));
    ctx.expect(p.run("saveAt", json!({"selector": format!("{second} .save")}))["code"] == 409, "충돌이 나지 않았다");
    p.run("typeAt", json!({"selector": format!("{first_} input"), "text": "먼저 저장한 이름"}));
    ctx.expect(p.run("saveAt", json!({"selector": format!("{first_} .save")}))["code"] == 200, "다른 칸을 저장하지 못했다");
    let clash = p.peek("text", json!({"selector": format!("{second} .clash")}));
    ctx.expect(s_of(&clash["text"]).contains("봇이 바꾼 이름"), "겹친 칸의 안내가 사라졌다");
    ctx.expect(p.peek("valueAt", json!({"selector": format!("{second} input")}))["value"] == "사람이 친 이름", "친 이름이 사라졌다");
}

fn inbox_while_flooded(ctx: &Ctx) {
    let (p, flood) = (ctx.person("desktop"), ctx.bot("bot-02"));
    let one = ctx.bot("bot-01");
    let first_ids: Vec<i64> = (0..5)
        .map(|i| id(&first(&one.capture(&json!([{"kind": "task", "title": format!("정리할 일 {i}"), "day": days_ago(0)}]), None, None))))
        .collect();
    p.run("open", json!({"path": "/inbox"}));
    let stop = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut n = 0;
            while !stop.load(Ordering::SeqCst) && n < 30 {
                flood.capture(&json!([{"kind": "task", "title": format!("쏟아지는 일 {n}"), "day": days_ago(0)}]), None, None);
                n += 1;
            }
        });
        for &i in &first_ids {
            p.run("openRow", json!({"id": i}));
            p.run("area", json!({"name": "건강"}));
            p.run("cancel", json!({}));
            p.run("wait", json!({"ms": 300}));
        }
        stop.store(true, Ordering::SeqCst);
    });
    p.run("reload", json!({}));
    let rows: BTreeSet<i64> = p.run("rows", json!({}))["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    let left: Vec<i64> = first_ids.iter().filter(|i| rows.contains(i)).copied().collect();
    ctx.expect(left.is_empty(), format!("정리한 일이 인박스에 남았다 {left:?}"));
    ctx.expect(first_ids.iter().all(|&i| truthy(&item(ctx, i)["areas"])), "영역이 붙지 않은 일이 있다");
}

// ---- 다른 기능 겹침 ----

fn number_shift(ctx: &Ctx) {
    let (a, b) = (ctx.bot("bot-01"), ctx.bot("bot-02"));
    for i in 0..3 {
        a.capture(&json!([{"kind": "task", "title": format!("오늘 일 {i}"), "day": days_ago(0)}]), None, None);
    }
    let tasks = a.read("today", &json!({}))["tasks"].clone();
    let pick = tasks
        .as_array()
        .into_iter()
        .flatten()
        .find(|t| t["no"].as_i64().unwrap_or(0) >= 2 && t["status"] == "todo")
        .cloned()
        .unwrap_or_else(|| panic!("StopIteration: 고를 일이 없다"));
    b.capture(&json!([{"kind": "task", "title": "앞에 끼어든 일", "day": days_ago(0)}]), None, None);
    a.set(id(&pick), ver(&pick), &json!({"status": "done"}));
    ctx.expect(item(ctx, id(&pick))["status"] == "done", "고른 일이 끝나지 않았다");
}

fn rename_race(ctx: &Ctx) {
    let (owner, bot) = (ctx.bot(ctx.world.owner), ctx.bot("bot-01"));
    for r in 0..ROUNDS {
        let old = format!("이름 바꿀 프로젝트 {r}");
        let p = owner.project(&old, "project", Some("진행중"), None)["project"].clone();
        let (pi, pv) = (id(&p), ver(&p));
        let (o, b, old) = (&owner, &bot, &old);
        let acts = race(
            ctx,
            vec![
                job(move || o.set(pi, pv, &json!({"title": format!("새 이름 {r}")}))),
                job(move || b.capture(&json!([{"kind": "task", "title": format!("옛 이름으로 {r}"), "project": old}]), None, None)),
            ],
        );
        ctx.expect(acts.iter().all(|a| matches!(a.status, St::Code(200 | 201))), format!("C4 결과가 다르다 {:?}", statuses(&acts)));
        let made = acts.iter().find(|a| a.op == "capture").expect("남기기 줄");
        ctx.expect(item(ctx, int(&made.result["ids"][0]))["project_id"] == json!(pi), "C4 다른 곳으로 들어갔다");
    }
}

fn finish_race(ctx: &Ctx) {
    let (owner, bot) = (ctx.bot(ctx.world.owner), ctx.bot("bot-01"));
    for r in 0..ROUNDS {
        let name = format!("끝낼 프로젝트 {r}");
        let p = owner.project(&name, "project", Some("진행중"), None)["project"].clone();
        let (pi, pv) = (id(&p), ver(&p));
        let (o, b, name) = (&owner, &bot, &name);
        let acts = race(
            ctx,
            vec![
                job(move || o.set(pi, pv, &json!({"status": "완료"}))),
                job(move || b.capture(&json!([{"kind": "task", "title": format!("끝날 때 남긴 일 {r}"), "project": name}]), None, None)),
            ],
        );
        let made = acts.iter().find(|a| a.op == "capture").expect("남기기 줄");
        let page = bot.read("project", &json!({"id": pi}));
        let todo: Vec<Value> = page["todo"].as_array().into_iter().flatten().map(|t| t["id"].clone()).collect();
        ctx.expect(todo.contains(&made.result["ids"][0]), "C5 남긴 일이 프로젝트에 없다");
    }
}

fn move_and_link(ctx: &Ctx) {
    let (a, b, s) = (ctx.bot("bot-01"), ctx.bot("bot-02"), &ctx.world.seeded);
    let names = sorted_keys(&s.projects);
    for r in 0..ROUNDS {
        let t = first(&a.capture(&json!([{"kind": "task", "title": format!("옮기며 이을 일 {r}"), "project": names[0]}]), None, None));
        let (ti, tv, to, area) = (id(&t), ver(&t), &names[1], s.areas["공부"]);
        let (a2, b2) = (&a, &b);
        race(ctx, vec![job(move || a2.set(ti, tv, &json!({"project": to}))), job(move || b2.link(ti, area, "area"))]);
        let now = item(ctx, ti);
        let linked = now["areas"].as_array().into_iter().flatten().any(|x| x["name"] == "공부" && truthy(&x["link_id"]));
        ctx.expect(
            now["project_id"] == json!(s.projects[&names[1]]) && linked,
            format!("C6 한쪽이 사라졌다 {} {}", now["project"], now["areas"]),
        );
    }
}

fn read_while_linking(ctx: &Ctx) {
    let (s, a, b) = (&ctx.world.seeded, ctx.bot("bot-01"), ctx.bot("bot-02"));
    let (area, p) = (s.areas["집안일"], s.projects[&sorted_keys(&s.projects)[11]]);
    let (a, b) = (&a, &b);
    together(vec![
        job(move || {
            for _ in 0..10 {
                let out = a.link(p, area, "area");
                a.unlink(id(&out));
            }
        }),
        job(move || {
            for _ in 0..20 {
                let page = b.read("project", &json!({"id": area}));
                ctx.expect(has(&page, "todo"), format!("C7 영역을 읽지 못했다 {}", short(&page)));
            }
        }),
    ]);
}

fn purge_race(ctx: &Ctx) {
    let (owner, bot) = (ctx.bot(ctx.world.owner), ctx.bot("bot-01"));
    open_purge(&owner);
    for r in 0..ROUNDS {
        let made = owner.project(&format!("지울 영역 {r}"), "area", Some("진행중"), None)["project"].clone();
        let key = ctx.ledger.last().key;
        let doc: i64 = ctx.world.scalar(&format!("select document_id from core.items where id = {}", id(&made))).parse().unwrap();
        let t = first(&bot.capture(&json!([{"kind": "task", "title": format!("붙일 일 {r}")}]), None, None));
        let (o, b, k, ti, mi) = (&owner, &bot, &key, id(&t), id(&made));
        let acts = race(ctx, vec![job(move || o.purge(doc, true, k.as_deref())), job(move || b.link(ti, mi, "area"))]);
        let purge = acts.iter().find(|a| a.op == "purge").expect("지우기 줄");
        let link = acts.iter().find(|a| a.op == "link").expect("잇기 줄");
        ctx.expect(
            (purge.status == St::Code(200)) != (link.status == St::Code(200)),
            format!("C8 둘 다 되거나 둘 다 안 됐다 {:?}", statuses(&acts)),
        );
        if purge.status == St::Code(200) {
            ctx.expect(item_gone(ctx, mi), "C8 지웠는데 영역이 남았다");
        } else {
            ctx.expect(truthy(&item(ctx, ti)["areas"]), "C8 연결이 사라졌다");
        }
    }
}

fn item_gone(ctx: &Ctx, i: i64) -> bool {
    ctx.world.scalar(&format!("select count(*) from core.items where id = {i}")) == "0"
}

fn board_race(ctx: &Ctx) {
    let (s, bot, p) = (&ctx.world.seeded, ctx.bot("bot-01"), ctx.person("desktop"));
    let client = s.clients["거래처 02"];
    let t =
        first(&bot.capture(&json!([{"kind": "task", "title": "겹쳐 끌 일", "project": "프로젝트 02", "day": "2026-01-01"}]), None, None));
    p.run("open", json!({"path": format!("/canvas/{client}")}));
    bot.set(id(&t), ver(&t), &json!({"project": "프로젝트 05"}));
    let got = p.run("drag", json!({"from": format!("[data-card=\"{}\"]", id(&t)), "to": "[data-sec=\"own\"]"}));
    let now = item(ctx, id(&t));
    let at = now["project_id"].as_i64();
    ctx.expect(
        (got["code"] == 200 || got["code"] == 409) && (at == Some(client) || at == Some(s.projects["프로젝트 05"])),
        format!("C9 일이 엉뚱한 곳에 있다 {got} {}", now["project"]),
    );
}

fn type_race(ctx: &Ctx) {
    let (a, b) = (ctx.bot("bot-01"), ctx.bot("bot-02"));
    let mut spec = daily_spec();
    spec["name"] = json!("겹침 틀");
    a.put_type(&spec);
    for r in 0..ROUNDS {
        spec["props"].as_array_mut().unwrap().push(prop(&format!("더한 칸 {r}")));
        let v: i64 = ctx.world.scalar("select version from core.types where name = '겹침 틀'").parse().unwrap();
        let mut s = spec.clone();
        s["expected_version"] = json!(v);
        let (a2, b2, s) = (&a, &b, &s);
        let acts = race(
            ctx,
            vec![job(move || a2.put_type(s)), job(move || b2.daily("겹침 틀", &days_ago(r as i64), &json!({"오전": "맑음"}), None))],
        );
        let got: Vec<String> = acts.iter().map(|x| format!("{} {} {:?}", x.op, x.status, x.error)).collect();
        ctx.expect(acts.iter().all(|x| matches!(x.status, St::Code(200 | 201))), format!("C10 결과가 다르다 {got:?}"));
    }
}

fn search_after_write(ctx: &Ctx) {
    let (a, b) = (ctx.bot("bot-01"), ctx.bot("bot-02"));
    for r in 0..ROUNDS {
        let word = format!("겹침단어{}x{r}", ctx.seed);
        a.capture(&json!([{"kind": "note", "title": word}]), None, None);
        let hits = b.read("search", &json!({"q": word}));
        ctx.expect(truthy(&hits["rows"]), format!("C11 방금 남긴 말을 못 찾았다 {word}"));
    }
}

/// tailnet 쪽 손잡이에 고치기를 보낸다.
fn request_edit(port: u16, body: &Value) -> (u16, Value) {
    let raw = body.to_string().into_bytes();
    let r = http::try_request(port, "POST", "/edit", Some(&raw), &[("X-Engram-Edit", "1")], Duration::from_secs(15))
        .unwrap_or_else(|e| panic!("{e}"));
    (r.status, if r.body.is_empty() { json!({}) } else { r.json() })
}

fn devices(ctx: &Ctx) {
    let (w, bot) = (ctx.world, ctx.bot("bot-01"));
    let t = first(&bot.capture(&json!([{"kind": "task", "title": "기기 시험"}]), None, None));
    let body = json!({"op": "done", "id": id(&t), "version": ver(&t)});
    for (who, want) in [("botbox", 403), ("phone", 200)] {
        std::fs::write(w.work().join("whois-as"), who).unwrap();
        let (code, out) = request_edit(w.tailnet, &body);
        ctx.expect(code == want, format!("C12 {who} 결과가 다르다 {code} {out}"));
    }
}

// ---- 장애 ----

/// 봇 n 개가 각자 each 번 남긴다. 실패하면 같은 출처키로 다시 보낸다.
fn workers<'s, 'a: 's>(bots: &'s [Arc<Bot<'a>>], each: usize, make: &'s (dyn Fn(&Bot, usize) -> Value + Sync)) -> Vec<Job<'s, ()>> {
    bots.iter()
        .map(|b| {
            job(move || {
                for i in 0..each {
                    b.capture_until(&make(b, i), None);
                }
            })
        })
        .collect()
}

fn one_task(tag: &'static str) -> impl Fn(&Bot, usize) -> Value + Sync {
    move |b, i| json!([{"kind": "task", "title": format!("{tag} {} {i}", b.name)}])
}

fn cut_and_resend(ctx: &Ctx) {
    let bot = ctx.bot("bot-01");
    for r in 0..10 {
        let key = format!("D1:{}:{r}", ctx.seed);
        let items = json!([{"kind": "task", "title": format!("끊긴 일 {r}")}, {"kind": "note", "title": format!("끊긴 메모 {r}")}]);
        bot.capture_cut(&items, &key);
        bot.capture_until(&items, Some(&key));
        let n = ctx.world.scalar(&format!(
            "select count(*) from core.items where document_id = (select id from core.documents where source_key = '{key}')"
        ));
        ctx.expect(n == "2", format!("D1 항목이 {n}개다"));
    }
}

fn restart_during_writes(ctx: &Ctx) {
    let bots = crew(ctx, 3);
    let make = one_task("재시작");
    let mut jobs = workers(&bots, 15, &make);
    jobs.push(job(|| {
        std::thread::sleep(Duration::from_millis(400));
        ctx.world.restart_api();
    }));
    together(jobs);
    ctx.expect(has(&ctx.bot("bot-09").read("today", &json!({})), "tasks"), "D2 재시작 뒤 읽지 못한다");
}

fn restart_screen_under_person(ctx: &Ctx) {
    let (bot, p) = (ctx.bot("bot-01"), ctx.person("desktop"));
    let t = first(&bot.capture(&json!([{"kind": "task", "title": "화면 재시작 일", "day": days_ago(0)}]), None, None));
    p.run("open", json!({"path": "/inbox"}));
    p.run("openRow", json!({"id": id(&t)}));
    p.run("fill", json!({"field": "body", "text": "재시작 전에 친 글"}));
    ctx.world.stop_screen();
    let down = p.peek("saveBlind", json!({}));
    ctx.expect(down["open"] == 1 && truthy(&down["said"]), format!("D3 닿지 않는다는 안내가 없다 {down}"));
    if p.run("value", json!({"field": "body"}))["value"] != "재시작 전에 친 글" {
        p.lost_text("화면 서버가 멈춘 사이 본문 칸이 지워졌다");
    }
    ctx.world.start_screen_again();
    let up = p.run("saveBlind", json!({}));
    ctx.expect(item(ctx, id(&t))["body"] == "재시작 전에 친 글", format!("D3 다시 저장되지 않았다 {up}"));
}

fn read_only_window(ctx: &Ctx) {
    let bot = ctx.bot("bot-01");
    let items = json!([{"kind": "task", "title": "읽기 전용 중"}]);
    ctx.world.read_only(true);
    let tried = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        bot.capture(&items, Some("D4:하나"), None);
        ctx.expect(bot.last().status == St::Code(423), format!("D4 읽기 전용인데 {}", bot.last().status));
    }));
    ctx.world.read_only(false);
    if let Err(e) = tried {
        std::panic::resume_unwind(e);
    }
    bot.capture_until(&items, Some("D4:하나"));
    ctx.expect(bot.last().status == St::Code(201), format!("D4 풀린 뒤 {}", bot.last().status));
}

fn kill_during_writes(ctx: &Ctx) {
    let bots = crew(ctx, 3);
    let pair = |b: &Bot, i: usize| json!([{"kind": "task", "title": format!("끊김 {} {i}", b.name)}, {"kind": "note", "title": format!("끊김 메모 {} {i}", b.name)}]);
    let mut jobs = workers(&bots, 15, &pair);
    jobs.push(job(|| {
        for _ in 0..8 {
            std::thread::sleep(Duration::from_millis(200));
            ctx.world.kill_connections();
        }
    }));
    together(jobs);
}

fn dump_during_writes(ctx: &Ctx) {
    let bots = crew(ctx, 3);
    let make = one_task("덤프");
    let mut jobs = workers(&bots, 15, &make);
    jobs.push(job(|| (0..3).for_each(|_| ctx.world.dump())));
    together(jobs);
}

fn no_models(ctx: &Ctx) {
    let bot = ctx.bot("bot-01");
    ctx.world.stop_models();
    bot.capture(&json!([{"kind": "note", "title": "모델없이찾는말"}]), None, None);
    let hits = bot.read("search", &json!({"q": "모델없이찾는말"}));
    ctx.expect(truthy(&hits["rows"]) && truthy(&hits["partial"]), format!("D7 키워드로 찾고 모델이 빠졌다고 알려야 한다 {hits}"));
    ctx.world.start_models();
}

fn hung_models(ctx: &Ctx) {
    let bot = ctx.bot("bot-01");
    bot.capture(&json!([{"kind": "note", "title": "멈춘모델로찾는말"}]), None, None);
    ctx.world.hang_models();
    let tried = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let hits = bot.read("search", &json!({"q": "멈춘모델로찾는말"}));
        ctx.expect(truthy(&hits["rows"]) && truthy(&hits["partial"]), format!("D9 키워드로 찾고 모델이 빠졌다고 알려야 한다 {hits}"));
        let ms = ctx.ledger.last().ms;
        ctx.expect(ms < 20000.0, format!("D9 너무 오래 기다렸다 {ms:.0}ms"));
    }));
    ctx.world.wake_models();
    if let Err(e) = tried {
        std::panic::resume_unwind(e);
    }
}

fn links_lock_held(ctx: &Ctx) {
    let (w, plain, tied) = (ctx.world, ctx.bot("bot-01"), ctx.bot("bot-02"));
    let t = first(&plain.capture(&json!([{"kind": "task", "title": "잠금 중 이을 일"}]), None, None));
    let (ti, area) = (id(&t), w.seeded.areas["건강"]);
    let mut lock_ = w.hold_links_lock(35);
    std::thread::sleep(Duration::from_millis(500));
    let n = ctx.ledger.len();
    let (pl, ty) = (&plain, &tied);
    let got = together(vec![
        job(move || {
            for i in 0..20 {
                pl.capture(&json!([{"kind": "task", "title": format!("잠금 중 평범한 일 {i}")}]), None, None);
            }
            None
        }),
        job(move || {
            ty.link(ti, area, "area");
            Some(ty.last().status)
        }),
    ]);
    let first_ = got[1].clone().map_or("None".into(), |s| s.to_string());
    let _ = lock_.wait();
    let slow = ctx.ledger.since(n).iter().filter(|a| a.actor == "bot-01" && a.ms > 2000.0).count();
    ctx.expect(slow == 0, format!("D8 연결과 상관없는 남기기가 막혔다 {slow}건"));
    tied.link(ti, area, "area");
    ctx.expect(tied.last().status == St::Code(200), format!("D8 풀린 뒤 잇지 못했다 {}, 처음 {first_}", tied.last().status));
    ctx.expect(item(ctx, ti)["areas"].as_array().map_or(0, Vec::len) == 1, "D8 연결이 하나가 아니다");
}

// ---- 하루, 한계 ----

/// 낮 대본. 남기기 60%, 고치기 25%, 영역·연결 10%, 읽기 5%.
pub fn day_steps(rng: &mut Rng, s: &Seeded, n: usize) -> Vec<Value> {
    let (tasks, names, areas) = (&s.tasks, sorted_keys(&s.projects), sorted_keys(&s.areas));
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let r = rng.random();
        if r < 0.60 {
            let shapes = [json!({}), json!({}), json!({"project": rng.choice(&names)}), json!({"areas": [rng.choice(&areas)]})];
            let shape = rng.choice(&shapes);
            let mut it = json!({"kind": rng.choice(&["task", "task", "note"]), "title": format!("하루 기록 {i}")});
            it.as_object_mut().unwrap().extend(shape.as_object().unwrap().clone());
            out.push(json!({"do": "capture", "items": [it]}));
        } else if r < 0.85 {
            let changes = [
                json!({"title": format!("하루 고침 {i}")}),
                json!({"day": format!("2026-12-{:02}", i % 27 + 1)}),
                json!({"project": rng.choice(&names)}),
            ];
            let changes = rng.choice(&changes);
            out.push(json!({"do": "set", "id": rng.choice(tasks), "changes": changes}));
        } else if r < 0.95 {
            let a = rng.choice(tasks);
            out.push(json!({"do": "link", "a": a, "b": s.areas[&rng.choice(&areas)], "kind": "area"}));
        } else {
            let reads = [
                json!({"do": "read", "name": "today", "args": {}}),
                json!({"do": "read", "name": "search", "args": {"q": "하루 기록"}}),
                json!({"do": "read", "name": "project", "args": {"id": s.areas[&rng.choice(&areas)]}}),
            ];
            out.push(rng.choice(&reads));
        }
    }
    out
}

fn route_of(i: usize) -> &'static str {
    if i.is_multiple_of(3) { "cli" } else { "http" }
}

/// 사람의 하루. 대시보드와 할 일을 보고, 인박스를 줄마다 정리하고, 영역 페이지를 연다.
fn person_day(ctx: &Ctx, device: &str, deadline: Instant, pause: f64) {
    let (w, p) = (ctx.world, ctx.person(device));
    let areas = sorted_keys(&w.seeded.areas);
    let mut n = 0;
    while Instant::now() < deadline {
        n += 1;
        let area = &areas[n % areas.len()];
        p.run("open", json!({"path": "/inbox"}));
        let rows = p.peek("rows", json!({}))["ids"].clone();
        if let Some(i) = rows.as_array().and_then(|r| r.first()).and_then(Value::as_i64)
            && p.peek("openRow", json!({"id": i}))["ok"] == true
        {
            p.peek("area", json!({"name": area}));
            p.peek("cancel", json!({}));
        }
        p.run("open", json!({"path": "/tasks"}));
        p.run("open", json!({"path": format!("/project/{}", w.seeded.areas[area])}));
        p.run("open", json!({"path": "/"}));
        std::thread::sleep(Duration::from_secs_f64(pause));
    }
}

fn day_flow(ctx: &Ctx) {
    let (w, n) = (ctx.world, ctx.world.scale);
    let (secs, s) = (w.minutes * 60.0, &w.seeded);
    let bots: Vec<Arc<Bot>> = (0..n).map(|i| ctx.bot_on(&format!("bot-{:02}", i + 1), route_of(i))).collect();
    let gap = 2.0; // 봇 하나가 평균 2초에 한 번 움직인다. 실제보다 훨씬 잦게 잡는다
    let deadline = Instant::now() + Duration::from_secs_f64(secs);
    let reads = |what: &'static str| bots.iter().map(|b| job(move || drop(b.read(what, &json!({}))))).collect::<Vec<_>>();
    together(reads("today")); // 아침 브리핑
    let mut jobs: Vec<Job<()>> = bots
        .iter()
        .enumerate()
        .map(|(i, b)| {
            job(move || {
                let mut rng = Rng::new(format!("{}:{i}", ctx.seed));
                for st in day_steps(&mut rng, s, (secs / gap * 2.0) as usize + 1) {
                    if Instant::now() >= deadline {
                        return;
                    }
                    quiet_play(ctx, b, &st);
                    std::thread::sleep(Duration::from_secs_f64(rng.expovariate(1.0 / gap)));
                }
            })
        })
        .collect();
    // 정각 몰림. 봇 전부가 같은 시각에 깨어나 오늘을 읽는다
    jobs.push(job(|| {
        for _ in 0..5 {
            std::thread::sleep(Duration::from_secs_f64(secs / 6.0));
            together(reads("today"));
        }
    }));
    if w.people {
        for (i, device) in ["desktop", "phone"].iter().take(if n <= 3 { 1 } else { 2 }).enumerate() {
            jobs.push(job(move || person_day(ctx, device, deadline, 5.0 + i as f64)));
        }
    }
    together(jobs);
    together(reads("triage")); // 저녁 질문
    w.dump(); // 밤 덤프
}

/// 겹치는 흐름에서는 충돌이 정상이다. 틀린 답은 판정기가 본다.
fn quiet_play(ctx: &Ctx, bot: &Bot, st: &Value) {
    match st["do"].as_str().unwrap_or("") {
        "set" => {
            let out = bot.read("item", &json!({"id": st["id"]}));
            if let Some(v) = out["version"].as_i64() {
                bot.set(id(st), v, &st["changes"]);
            }
        }
        "link" => {
            let out = bot.link(int(&st["a"]), int(&st["b"]), &s_of(&st["kind"]));
            if let Some(l) = out["id"].as_i64() {
                bot.unlink(l);
            }
        }
        _ => play(ctx, bot, st),
    }
}

fn find_the_limit(ctx: &Ctx) {
    let bots = crew(ctx, 30);
    for size in [25, 50, 100, 150] {
        let n = ctx.ledger.len();
        let t0 = Instant::now();
        let bots = &bots;
        together(
            (0..size)
                .map(|i| {
                    job(move || {
                        let b = &bots[i % 30];
                        b.capture(&json!([{"kind": "task", "title": format!("한계 {size} {i}")}]), None, None);
                        b.read("today", &json!({}));
                    })
                })
                .collect(),
        );
        let acts = ctx.ledger.since(n);
        let max = acts.iter().map(|a| a.ms).fold(0.0, f64::max);
        let mut codes: IndexMap<String, usize> = IndexMap::new();
        for a in &acts {
            *codes.entry(a.status.to_string()).or_default() += 1;
        }
        let errors: BTreeSet<&str> = acts.iter().filter_map(|a| a.error.as_deref()).collect();
        let log = String::from_utf8_lossy(&std::fs::read(ctx.world.work().join("api.log")).unwrap_or_default()).into_owned();
        lock(&ctx.notes).push(format!(
            "동시 {size}: {:.1}초, 상태 {codes:?}, 최대 {:.1}초, 오류 {:?}, API 파일 수 바닥 {}번, 연결 한도 {}번",
            t0.elapsed().as_secs_f64(),
            max / 1000.0,
            errors.iter().take(3).collect::<Vec<_>>(),
            log.matches("Too many open files").count(),
            log.matches("too many clients").count()
        ));
    }
}

// ---- 작업판 ----

fn work_bots<'a>(ctx: &Ctx<'a>) -> Vec<Arc<Bot<'a>>> {
    vec![ctx.bot_on("bot-01", "cli"), ctx.bot_on("bot-02", "http"), ctx.bot_on("bot-03", "http")]
}

fn work_project(ctx: &Ctx) -> (String, i64) {
    let name = sorted_keys(&ctx.world.seeded.projects)[0].clone();
    let pid = ctx.world.seeded.projects[&name];
    (name, pid)
}

fn work_rows(ctx: &Ctx, pid: i64, ids: &BTreeSet<i64>) -> IndexMap<i64, Value> {
    let page = ctx.bot("bot-02").read("work", &json!({"id": pid}));
    page["items"]
        .as_array()
        .unwrap_or_else(|| panic!("KeyError: 'items' {}", short(&page)))
        .iter()
        .filter(|r| ids.contains(&id(r)))
        .map(|r| (id(r), r.clone()))
        .collect()
}

fn work_round(ctx: &Ctx) {
    let bots = work_bots(ctx);
    let (name, pid) = work_project(ctx);
    let n = 4 * ctx.world.scale;
    let items: Vec<Value> = (0..n)
        .map(|i| {
            let mut it = json!({"key": format!("k{i}"), "title": format!("판 일 {i}")});
            if i % 3 != 0 {
                it["after"] = json!([format!("k{}", i - 1)]);
            }
            it
        })
        .collect();
    let made = bots[1].work("add", "", None, None, json!({"project": name, "repo": "o/sim", "items": items, "text": "판을 짠다"}));
    let ids: BTreeSet<i64> =
        made["items"].as_array().unwrap_or_else(|| panic!("KeyError: 'items' {}", short(&made))).iter().map(id).collect();
    ctx.expect(ids.len() == n, format!("W1 일이 {}개다", ids.len()));
    let mut winners: IndexMap<i64, String> = IndexMap::new();
    for _ in 0..=n {
        let ready: Vec<i64> = work_rows(ctx, pid, &ids).values().filter(|r| r["stage"] == "ready").map(id).collect();
        if ready.is_empty() {
            break;
        }
        for i in ready {
            let acts = race(
                ctx,
                bots.iter()
                    .map(|b| job(move || b.work("claim", &format!("{}-s", b.name), Some(argv(&[i])), Some(i), json!({"id": i}))))
                    .collect(),
            );
            let wins: Vec<&Act> = acts.iter().filter(|a| a.status == St::Code(200)).collect();
            let st = statuses(&acts);
            ctx.expect(
                wins.len() == 1 && st[st.len().saturating_sub(2)..] == ["409", "409"],
                format!("W1 잡기가 하나가 아니다 {i} {st:?}"),
            );
            let who = bots
                .iter()
                .find(|b| wins.first().is_some_and(|w| w.actor == b.name))
                .unwrap_or_else(|| panic!("StopIteration: W1 {i} 를 잡은 봇이 없다"));
            winners.insert(i, who.name.clone());
            let s = format!("{}-s", who.name);
            let cli = who.route != "http";
            let post = cli.then(|| argv(&[i.to_string(), "--text".into(), format!("{i} 기록"), "--branch".into(), "b".into()]));
            who.work("post", &s, post, Some(i), json!({"id": i, "text": format!("{i} 기록"), "fields": {"branch": "b"}}));
            let done = cli.then(|| argv(&[i.to_string(), "--evidence".into(), "시험 통과".into()]));
            who.work("done", &s, done, Some(i), json!({"id": i, "evidence": "시험 통과"}));
        }
    }
    let rows = work_rows(ctx, pid, &ids);
    let won: BTreeSet<i64> = winners.keys().copied().collect();
    ctx.expect(won == ids, format!("W1 안 잡힌 일이 있다 {:?}", ids.difference(&won).collect::<Vec<_>>()));
    for (i, r) in &rows {
        let winner = winners.get(i).map_or(Value::Null, |w| json!(w));
        ctx.expect(
            r["status"] == "done" && r["assignee"] == winner && r["props"]["evidence"] == "시험 통과",
            format!("W1 장부와 DB 가 다르다 {i} {} {} {winner}", r["status"], r["assignee"]),
        );
    }
    let list: Vec<String> = ids.iter().map(ToString::to_string).collect();
    let left = ctx.world.scalar(&format!("select count(*) from core.claims where item_id in ({})", list.join(",")));
    ctx.expect(left == "0", format!("W1 잡기 줄이 남았다 {left}"));
}

fn add_work(b: &Bot, name: &str, title: &str, repo: &str) -> i64 {
    id(&first(&b.work("add", "", None, None, json!({"project": name, "repo": repo, "items": [{"title": title}]}))))
}

fn work_takeover(ctx: &Ctx) {
    let (a, b) = (ctx.bot_on("bot-01", "cli"), ctx.bot("bot-02"));
    let (name, pid) = work_project(ctx);
    for r in 0..ROUNDS {
        let i = add_work(&b, &name, &format!("넘길 일 {r}"), "o/sim");
        let one = BTreeSet::from([i]);
        a.work("claim", "dead", Some(argv(&[i.to_string(), "--text".into(), "시작".into()])), Some(i), json!({"id": i, "text": "시작"}));
        ctx.world.scalar(&format!("update core.claims set until = now() - interval '1 minute' where item_id = {i}"));
        ctx.expect(work_rows(ctx, pid, &one)[&i]["stage"] == "expired", format!("W2 만료로 안 보인다 {i}"));
        let took = b.work("claim", "live", None, Some(i), json!({"id": i}));
        ctx.expect(took["took_from"] == "bot-01" && truthy(&took["item"]["last_note"]), format!("W2 넘겨받기가 다르다 {took}"));
        a.work(
            "post",
            "dead",
            Some(argv(&[i.to_string(), "--text".into(), "늦은 글".into()])),
            Some(i),
            json!({"id": i, "text": "늦은 글"}),
        );
        let last = a.last();
        ctx.expect(
            last.status == St::Code(409) && last.error.as_deref() == Some("claimed"),
            format!("W2 죽은 세션이 썼다 {}", last.status),
        );
        a.work("touch", "dead", None, None, json!({}));
        ctx.expect(work_rows(ctx, pid, &one)[&i]["assignee"] == "bot-02", format!("W2 touch 가 일을 되찾았다 {i}"));
    }
}

fn work_shared_session(ctx: &Ctx) {
    let bot = ctx.bot("bot-02");
    let (name, _) = work_project(ctx);
    let items: Vec<Value> = (0..30).map(|i| json!({"title": format!("겹칠 일 {i}")})).collect();
    let ids: Vec<i64> = bot.work("add", "", None, None, json!({"project": name, "repo": "o/sim", "items": items}))["items"]
        .as_array()
        .unwrap_or_else(|| panic!("KeyError: 'items'"))
        .iter()
        .map(id)
        .collect();
    for &i in &ids {
        bot.work("claim", "shared", None, Some(i), json!({"id": i}));
    }
    let b = &bot;
    for r in 0..ROUNDS {
        let mut jobs: Vec<Job<Value>> = (0..3).map(|_| job(move || b.work("touch", "shared", None, None, json!({})))).collect();
        jobs.extend(ids[ids.len() - 3..].iter().map(|&i| job(move || b.work("claim", "shared", None, Some(i), json!({"id": i})))));
        jobs.extend(ids[..3].iter().map(|&i| {
            job(move || b.work("post", "shared", None, Some(i), json!({"id": i, "text": format!("{r} 기록 {i}"), "fields": {}})))
        }));
        let acts = race(ctx, jobs);
        ctx.expect(acts.iter().all(|a| a.status == St::Code(200)), format!("W3 결과가 다르다 {:?}", statuses(&acts)));
    }
}

fn work_same_words(ctx: &Ctx) {
    let (a, b) = (ctx.bot_on("bot-01", "cli"), ctx.bot("bot-02"));
    let (name, pid) = work_project(ctx);
    let i = add_work(&b, &name, "같은 글 일", "o/sim");
    let one = BTreeSet::from([i]);
    let stage = || s_of(&work_rows(ctx, pid, &one)[&i]["stage"]);
    let held = || ctx.world.scalar(&format!("select count(*) from core.claims where item_id = {i}"));
    let start =
        || a.work("claim", "s", Some(argv(&[i.to_string(), "--text".into(), "시작".into()])), Some(i), json!({"id": i, "text": "시작"}));
    for r in 0..2 {
        start();
        ctx.expect(stage() == "doing" && held() == "1", format!("W4 {r} 다시 잡아도 진행이 아니다 {} {}", stage(), held()));
        let pr = argv(&[i.to_string(), "--text".into(), "PR 을 열었다".into(), "--pr".into(), "https://x.test/1".into()]);
        a.work("post", "s", Some(pr), Some(i), json!({"id": i, "text": "PR 을 열었다", "fields": {"pr": "https://x.test/1"}}));
        ctx.expect(stage() == "review", format!("W4 {r} 다시 올려도 검토가 아니다 {}", stage()));
    }
    start();
    a.work("release", "s", Some(argv(&[i.to_string(), "--text".into(), "인계".into()])), Some(i), json!({"id": i, "text": "인계"}));
    ctx.expect(held() == "0", format!("W4 내려놓아도 잡기가 남았다 {}", held()));
    start();
    ctx.expect(held() == "1", format!("W4 내려놓은 뒤 다시 잡아도 잡기가 없다 {}", held()));
    a.work("done", "s", Some(argv(&[i.to_string(), "--evidence".into(), "머지".into()])), Some(i), json!({"id": i, "evidence": "머지"}));
    ctx.expect(stage() == "done", format!("W4 끝나지 않았다 {}", stage()));
}

const FAKE_GH: &str = r#"#!/bin/sh
case "$3" in
  *0 | *2) echo '{"state": "MERGED", "mergeCommit": {"oid": "c0ffee"}}' ;;
  *1) echo '{"state": "CLOSED", "mergeCommit": null}' ;;
  *) echo '{"state": "OPEN", "mergeCommit": null}' ;;
esac
"#;

fn work_settle(ctx: &Ctx) {
    use std::os::unix::fs::PermissionsExt;
    let (a, b) = (ctx.bot_on("bot-01", "cli"), ctx.bot("bot-02"));
    let (name, pid) = work_project(ctx);
    let url = "https://x.test/o/settle/pull/";
    let ids: Vec<i64> = ["머지된 일", "닫힌 일", "고치는 일", "열린 일"].iter().map(|t| add_work(&b, &name, t, "o/settle")).collect();
    for (n, &i) in ids.iter().enumerate() {
        b.work("claim", "s", None, Some(i), json!({"id": i}));
        b.work("post", "s", None, Some(i), json!({"id": i, "text": "PR 을 열었다", "fields": {"pr": format!("{url}{n}")}}));
    }
    let (merged, closed, redo, waiting) = (ids[0], ids[1], ids[2], ids[3]);
    b.work("claim", "s2", None, Some(redo), json!({"id": redo}));
    // 살아 있으면 서버가 따로 막는다
    ctx.world.scalar(&format!("update core.claims set until = now() - interval '1 minute' where item_id = {redo}"));
    let fake = Tmp::new("sim-gh");
    std::fs::write(fake.join("gh"), FAKE_GH).unwrap();
    std::fs::set_permissions(fake.join("gh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    a.prepend_path(fake.path());
    let (status, out) = a.cli(&argv(&["work", "settle", "--repo", "o/settle", "--actor", &a.name, "--session", ""]), b"");
    drop(fake);
    let rows = work_rows(ctx, pid, &ids.iter().copied().collect());
    let len = out.as_array().map_or_else(|| out.as_object().map_or(0, |o| o.len()), Vec::len);
    ctx.expect(status == St::Code(200) && len == 2, format!("W5 settle 이 {status} {out}"));
    ctx.expect(
        rows[&merged]["status"] == "done" && rows[&merged]["props"]["evidence"] == json!(format!("머지 c0ffee {url}0")),
        format!("W5 머지된 일 {}", rows[&merged]),
    );
    ctx.expect(rows[&closed]["stage"] == "expired" && !has(&rows[&closed]["props"], "pr"), format!("W5 닫힌 일 {}", rows[&closed]));
    ctx.expect(rows[&redo]["stage"] == "expired" && rows[&redo]["status"] == "todo", format!("W5 재작업을 건드렸다 {}", rows[&redo]));
    ctx.expect(rows[&waiting]["stage"] == "review", format!("W5 열린 PR 을 건드렸다 {}", rows[&waiting]));
}
