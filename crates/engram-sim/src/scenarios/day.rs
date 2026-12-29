//! 하루와 한계 시나리오: 사람 하루 흐름(낮 대본), 조용한 봇, 버티는 한계 찾기.

use super::*;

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

pub(super) fn route_of(i: usize) -> &'static str {
    if i.is_multiple_of(3) { "cli" } else { "http" }
}

/// 사람의 하루. 대시보드와 할 일을 보고, 인박스를 줄마다 정리하고, 영역 페이지를 연다.
pub(super) fn person_day(ctx: &Ctx, device: &str, deadline: Instant, pause: f64) {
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

pub(super) fn day_flow(ctx: &Ctx) {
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
pub(super) fn quiet_play(ctx: &Ctx, bot: &Bot, st: &Value) {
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

pub(super) fn find_the_limit(ctx: &Ctx) {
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
