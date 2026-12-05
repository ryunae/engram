//! 판 하나를 돌리고 보고서를 쓴다(`run_one`, `report`).

use std::path::Path;
use std::time::Instant;

use engram_testkit::{Value, json};

use crate::actors::{Act, Ledger};
use crate::check::{Breach, check_all, percentile};
use crate::scenarios::{Ctx, Scenario};
use crate::world::{World, lock};

pub const STAGES: [&str; 7] = ["solo", "same", "mixed", "fault", "day", "limit", "work"];

pub struct Row {
    pub id: &'static str,
    pub title: &'static str,
    pub ok: bool,
    pub crashed: Option<String>,
    pub calls: usize,
    pub good: usize,
    pub p50: f64,
    pub p95: f64,
    pub secs: f64,
    pub breaches: Vec<Breach>,
    pub acts: Vec<Act>,
    pub notes: Vec<String>,
}

pub fn run_one(sc: &Scenario, world: &World, seed: u64) -> Row {
    let ledger = Ledger::default();
    let ctx = Ctx::new(world, &ledger, seed, sc.id);
    let since = world.scalar("select now()");
    let t0 = Instant::now();
    let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (sc.run)(&ctx)));
    ctx.close();
    let crashed = got.err().map(|e| format!("panic: {}", crate::panic_text(&e).chars().take(300).collect::<String>()));
    let acts = ledger.acts();
    let mut breaches = lock(&ctx.breaches).clone();
    breaches.extend(check_all(world, &acts, sc.allow, Some(&since), sc.stage == "fault"));
    let ms: Vec<f64> = acts.iter().map(|a| a.ms).collect();
    Row {
        id: sc.id,
        title: sc.title,
        ok: breaches.is_empty() && crashed.is_none(),
        crashed,
        calls: ms.len(),
        good: acts.iter().filter(|a| a.status.ok()).count(),
        p50: percentile(&ms, 50),
        p95: percentile(&ms, 95),
        secs: (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
        breaches,
        acts,
        notes: lock(&ctx.notes).clone(),
    }
}

/// `report.md`, `breaches.json`, `acts.jsonl` 을 쓰고 보고서 글을 돌려준다.
pub fn report(stage: &str, seed: u64, scale: usize, rows: &[Row], folder: &Path) -> String {
    let good = rows.iter().filter(|r| r.ok).count();
    let mut lines = vec![
        format!("# 시뮬레이션 보고: {stage}"),
        String::new(),
        format!("시드 {seed}, 규모 {scale}. 합격 {good}/{}.", rows.len()),
        String::new(),
        "| 시나리오 | 내용 | 결과 | 호출 | 성공 | p50 ms | p95 ms | 초 |".into(),
        "|---|---|---|---|---|---|---|---|".into(),
    ];
    for r in rows {
        let res = if r.ok { "합격" } else { "실패" };
        lines.push(format!("| {} | {} | {res} | {} | {} | {:.0} | {:.0} | {:.1} |", r.id, r.title, r.calls, r.good, r.p50, r.p95, r.secs));
    }
    for r in rows.iter().filter(|r| !r.notes.is_empty()) {
        lines.extend([String::new(), format!("## {} 메모", r.id)]);
        lines.extend(r.notes.iter().map(|n| format!("- {n}")));
    }
    if rows.iter().any(|r| !r.ok) {
        lines.extend([String::new(), "## 어긴 것".into()]);
        for r in rows.iter().filter(|r| !r.ok) {
            lines.push(format!("### {} {}", r.id, r.title));
            lines.extend(r.crashed.iter().map(|c| format!("- 중단: {c}")));
            lines.extend(r.breaches.iter().map(|b| format!("- {}: {}", b.rule, b.detail)));
        }
    }
    let text = lines.join("\n") + "\n";
    std::fs::write(folder.join("report.md"), &text).unwrap();
    let mut by_id = serde_json::Map::new();
    for r in rows {
        by_id.insert(r.id.into(), json!(r.breaches.iter().map(Breach::json).collect::<Vec<_>>()));
    }
    std::fs::write(folder.join("breaches.json"), serde_json::to_string_pretty(&Value::Object(by_id)).unwrap()).unwrap();
    let mut acts = String::new();
    for r in rows {
        for a in &r.acts {
            let mut line = json!({"scenario": r.id});
            line.as_object_mut().unwrap().extend(a.json().as_object().unwrap().clone());
            acts.push_str(&format!("{line}\n"));
        }
    }
    std::fs::write(folder.join("acts.jsonl"), acts).unwrap();
    text
}
