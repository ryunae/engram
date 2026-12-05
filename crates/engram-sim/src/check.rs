//! 판정기. 판이 끝나면 장부와 DB 를 맞춰 본다. 규칙은 계획 문서의 R1~R11 이다.

use std::collections::{BTreeSet, HashMap, HashSet};

use engram_core::NO_PROJECT;
use engram_core::pg::lit_str;
use engram_testkit::{Value, json};
use indexmap::IndexMap;

use crate::actors::{Act, quote};
use crate::world::World;

#[derive(Clone, Debug, PartialEq)]
pub struct Breach {
    pub rule: String,
    pub detail: String,
}

impl Breach {
    pub fn new(rule: &str, detail: impl Into<String>) -> Breach {
        Breach { rule: rule.into(), detail: detail.into() }
    }

    pub fn json(&self) -> Value {
        json!({"rule": self.rule, "detail": self.detail})
    }
}

fn int(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| v.as_str().and_then(|s| s.parse().ok()).unwrap_or_else(|| panic!("정수가 아님: {v}")))
}

/// 글로. 없으면 `None`.
fn py(k: &Option<String>) -> String {
    k.clone().unwrap_or_else(|| "None".into())
}

type Docs = HashMap<(String, Option<String>), i64>;

fn documents(w: &World) -> Docs {
    let rows = w.rows(
        "select d.actor, d.source_key, count(i.id) as n from core.documents d left join core.items i on i.document_id = d.id \
         group by d.id, d.actor, d.source_key",
    );
    rows.iter()
        .map(|r| ((r["actor"].as_str().unwrap_or("").to_owned(), r["source_key"].as_str().map(str::to_owned)), int(&r["n"])))
        .collect()
}

fn item_events(w: &World) -> HashMap<(i64, i64), String> {
    w.rows("select item_id, version, actor from core.item_events")
        .iter()
        .map(|r| ((int(&r["item_id"]), int(&r["version"])), r["actor"].as_str().unwrap_or("").to_owned()))
        .collect()
}

fn link_events(w: &World, since: Option<&str>) -> HashMap<i64, String> {
    let newer = since.map_or(String::new(), |s| format!(" and received_at >= {}::timestamptz", lit_str(s)));
    w.rows(&format!("select link_id, actor from core.link_events where op = 'add'{newer}"))
        .iter()
        .map(|r| (int(&r["link_id"]), r["actor"].as_str().unwrap_or("").to_owned()))
        .collect()
}

fn has(a: &Act, k: &str) -> bool {
    a.result.get(k).is_some()
}

fn rule_r1(
    acts: &[Act],
    docs: &Docs,
    events: &HashMap<(i64, i64), String>,
    links: &HashMap<i64, String>,
    items: &HashSet<i64>,
    alive: &HashSet<i64>,
) -> Vec<Breach> {
    let mut out = Vec::new();
    let purged: HashSet<(String, Option<String>)> = acts
        .iter()
        .filter(|a| a.op == "purge" && a.status.ok())
        .map(|a| (a.actor.clone(), a.result.get("key").and_then(Value::as_str).map(str::to_owned)))
        .collect();
    for a in acts.iter().filter(|a| a.status.ok()) {
        let me = (a.actor.clone(), a.key.clone());
        let gone = purged.contains(&me);
        if a.op == "capture" && !docs.contains_key(&me) && !gone {
            out.push(Breach::new("R1", format!("{} 의 남기기 {} 가 성공했다는데 DB 에 없다", a.actor, py(&a.key))));
        }
        if a.op == "capture"
            && let Some(n) = a.result.get("n").map(int)
            && let Some(&have) = docs.get(&me)
            && have != n
        {
            out.push(Breach::new("R1", format!("{} 의 남기기 {} 의 항목 수가 {have}/{n} 다", a.actor, py(&a.key))));
        }
        if has(a, "made") && !items.contains(&int(&a.result["made"])) && !gone {
            out.push(Breach::new("R1", format!("{} 의 {} 가 만들었다는 항목 {} 이 없다", a.actor, a.op, a.result["made"])));
        }
        if has(a, "gone") && alive.contains(&int(&a.result["gone"])) {
            out.push(Breach::new("R1", format!("{} 가 뗐다는 연결 {} 이 남아 있다", a.actor, a.result["gone"])));
        }
        if has(a, "version") && !a.target.is_some_and(|t| events.contains_key(&(t, int(&a.result["version"])))) {
            let t = a.target.map_or("None".into(), |t| t.to_string());
            out.push(Breach::new("R1", format!("{} 의 {} {t} v{} 가 성공했다는데 기록이 없다", a.actor, a.op, a.result["version"])));
        }
        if has(a, "link") && !links.contains_key(&int(&a.result["link"])) {
            out.push(Breach::new("R1", format!("{} 의 연결 {} 가 성공했다는데 기록이 없다", a.actor, a.result["link"])));
        }
    }
    out
}

fn rule_r2(acts: &[Act], docs: &Docs) -> Vec<Breach> {
    let won: HashSet<(String, Option<String>)> = acts.iter().filter(|a| a.status.ok()).map(|a| (a.actor.clone(), a.key.clone())).collect();
    acts.iter()
        .filter(|a| {
            let me = (a.actor.clone(), a.key.clone());
            a.op == "capture"
                && a.status.refused()
                && a.error.as_deref() != Some("source_key_reused")
                && !won.contains(&me)
                && docs.contains_key(&me)
        })
        .map(|a| Breach::new("R2", format!("{} 의 남기기 {} 가 거절됐는데 DB 에 있다", a.actor, py(&a.key))))
        .collect()
}

fn rule_r3(acts: &[Act], docs: &Docs) -> Vec<Breach> {
    let mut out = Vec::new();
    for a in acts.iter().filter(|a| a.status.unanswered()) {
        if a.op == "capture"
            && let Some(&n) = docs.get(&(a.actor.clone(), a.key.clone()))
            && let Some(want) = a.result.get("n").map(int)
            && n != want
        {
            out.push(Breach::new("R3", format!("{} 의 남기기 {} 가 반쪽이다 ({n}/{want})", a.actor, py(&a.key))));
        }
    }
    out
}

fn rule_r4(acts: &[Act]) -> Vec<Breach> {
    let mut seen: IndexMap<(String, String), BTreeSet<Vec<i64>>> = IndexMap::new();
    for a in acts.iter().filter(|a| a.status.ok()) {
        if let (Some(k), Some(ids)) = (&a.key, a.result.get("ids").and_then(Value::as_array)) {
            let mut v: Vec<i64> = ids.iter().map(int).collect();
            v.sort();
            seen.entry((a.actor.clone(), k.clone())).or_default().insert(v);
        }
    }
    seen.into_iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(k, v)| Breach::new("R4", format!("{k:?} 가 서로 다른 항목을 답했다: {v:?}")))
        .collect()
}

fn rule_r5(w: &World) -> Vec<Breach> {
    // 기록을 지운 항목은 번호가 빈다
    let rows = w.rows(
        "select i.id, i.version, e.n, e.lo, e.hi from core.items i left join \
         (select item_id, count(*) as n, min(version) as lo, max(version) as hi from core.item_events group by item_id) e \
         on e.item_id = i.id where (e.item_id is null or e.lo <> 1 or e.n <> e.hi or e.hi <> i.version) \
         and not exists (select 1 from core.purges p where p.kind = 'history' and i.id = any (p.item_ids))",
    );
    rows.iter().map(|r| Breach::new("R5", format!("항목 {} 의 판 번호가 맞지 않다: {r}", r["id"]))).collect()
}

fn ids(w: &World, sql: &str, key: &str) -> BTreeSet<i64> {
    w.rows(sql).iter().map(|r| int(&r[key])).collect()
}

fn rule_r6(w: &World) -> Vec<Breach> {
    let alive = ids(
        w,
        "select a.link_id from core.link_events a left join core.link_events r \
         on r.link_id = a.link_id and r.op = 'remove' where a.op = 'add' and r.link_id is null",
        "link_id",
    );
    let now = ids(w, "select id from core.links", "id");
    if alive == now {
        return Vec::new();
    }
    let only = |a: &BTreeSet<i64>, b: &BTreeSet<i64>| a.difference(b).take(5).copied().collect::<Vec<_>>();
    vec![Breach::new("R6", format!("연결 기록과 연결 표가 다르다: 기록에만 {:?}, 표에만 {:?}", only(&alive, &now), only(&now, &alive)))]
}

const OPEN_TASKS: &str = "select s.id from core.state_at('infinity') s where s.kind = 'task' and s.status = 'todo' and ";

fn id_set(rows: &Value) -> BTreeSet<i64> {
    rows.as_array().map_or_else(BTreeSet::new, |a| a.iter().map(|t| int(&t["id"])).collect())
}

/// 인박스와 영역 페이지를 따로 센 값과 맞춘다. `get` 은 API GET 이다(시험이 바꿔 끼운다).
pub fn rule_r7(w: &World, get: &dyn Fn(&str) -> Value) -> Vec<Breach> {
    let mut out = Vec::new();
    let want = ids(
        w,
        "select s.id from core.state_at('infinity') s where s.kind = 'task' and s.status in ('todo', 'blocked') \
         and s.project_id is null and not exists (select 1 from core.links l where l.from_id = s.id and l.kind = 'area')",
        "id",
    );
    let page = get(&format!("/project?name={}", quote(NO_PROJECT)));
    let have: BTreeSet<i64> = id_set(&page["todo"]).union(&id_set(&page["blocked"])).copied().collect();
    if want != have {
        let only = |a: &BTreeSet<i64>, b: &BTreeSet<i64>| a.difference(b).take(5).copied().collect::<Vec<_>>();
        out.push(Breach::new("R7", format!("인박스가 다르다: 따로 센 값에만 {:?}, API 에만 {:?}", only(&want, &have), only(&have, &want))));
    }
    for row in get("/projects?subkind=area&all=1").as_array().cloned().unwrap_or_default() {
        let i = int(&row["id"]);
        let counted = ids(
            w,
            &format!(
                "{OPEN_TASKS}(s.project_id = {i} or exists (select 1 from core.links l where l.from_id = s.id and l.to_id = {i} and l.kind = 'area') \
                 or s.project_id in (select l.from_id from core.links l where l.to_id = {i} and l.kind in ('area', 'parent')))"
            ),
            "id",
        );
        let shown = id_set(&get(&format!("/project?id={i}"))["todo"]);
        if counted != shown || row["todo"] != json!(counted.len()) {
            let name = row["name"].as_str().unwrap_or("");
            out.push(Breach::new(
                "R7",
                format!("영역 {name} 이 다르다: 따로 센 값 {}, 페이지 {}, 목록 {}", counted.len(), shown.len(), row["todo"]),
            ));
        }
    }
    out
}

/// 연결은 같은 것을 다시 이어도 처음 한 행이다. 그래서 연결은 이은 봇들 가운데 하나면 맞다. `links` 는 이 판에 생긴 연결만 준다.
fn rule_r8(acts: &[Act], events: &HashMap<(i64, i64), String>, links: &HashMap<i64, String>) -> Vec<Breach> {
    let mut out = Vec::new();
    let mut linked: IndexMap<i64, BTreeSet<String>> = IndexMap::new();
    for a in acts.iter().filter(|a| a.status.ok()) {
        if has(a, "link") {
            linked.entry(int(&a.result["link"])).or_default().insert(a.actor.clone());
        }
        if has(a, "version")
            && let Some(who) = a.target.and_then(|t| events.get(&(t, int(&a.result["version"]))))
            && *who != a.actor
        {
            let t = a.target.map_or("None".into(), |t| t.to_string());
            out.push(Breach::new("R8", format!("{} {t} 의 기록 이름표가 {who} 인데 장부는 {} 다", a.op, a.actor)));
        }
    }
    // 사람이 화면에서 먼저 이었으면 봇은 같은 연결을 돌려받는다
    let people: BTreeSet<String> = acts.iter().filter(|a| a.route == "screen").map(|a| a.actor.clone()).collect();
    for (link, actors) in linked {
        if let Some(who) = links.get(&link)
            && !actors.contains(who)
            && !people.contains(who)
        {
            out.push(Breach::new("R8", format!("연결 {link} 의 기록 이름표가 {who} 인데 장부는 {actors:?} 다")));
        }
    }
    out
}

/// 5xx 와 답 없음은 어긴 것이다. 장애를 일부러 넣은 판에서는 같은 일을 다시 보내 성공한 것만 넘긴다.
fn rule_r9(w: &World, acts: &[Act], fault: bool) -> Vec<Breach> {
    let ident = |a: &Act| match &a.key {
        Some(k) => (a.actor.clone(), k.clone()),
        None => (a.actor.clone(), format!("{}\u{0}{:?}", a.op, a.target)),
    };
    let won: HashSet<(String, String)> = if fault { acts.iter().filter(|a| a.status.ok()).map(ident).collect() } else { HashSet::new() };
    let mut out: Vec<Breach> = acts
        .iter()
        .filter(|a| a.status.unanswered() && !won.contains(&ident(a)))
        .map(|a| {
            let what = a.target.map_or_else(|| py(&a.key), |t| t.to_string());
            Breach::new("R9", format!("{} 의 {} {what} 가 {}: {}", a.actor, a.op, a.status, py(&a.error)))
        })
        .collect();
    if !acts.is_empty() && !acts.iter().any(|a| a.status.ok()) {
        out.push(Breach::new("R9", format!("호출 {}번 중 성공이 하나도 없다", acts.len())));
    }
    let dead: i64 = w.scalar("select coalesce(deadlocks, 0) from pg_stat_database where datname = current_database()").parse().unwrap_or(0);
    if dead != 0 {
        out.push(Breach::new("R9", format!("교착 {dead}건")));
    }
    out
}

pub const READS: [&str; 13] =
    ["today", "day", "period", "search", "project", "projects", "item", "resolve", "triage", "changes", "activity", "board", "work"];
/// 단독 실측 p95(쓰기 0.14초, 읽기 0.21초)의 약 5배. 화면은 계획값 그대로.
fn limit_ms(kind: &str) -> f64 {
    match kind {
        "write" => 800.0,
        "read" => 1000.0,
        _ => 3000.0,
    }
}
/// 답을 못 받으면 봇이 기다린 만큼 느린 것으로 센다.
pub const SLOW_MS: f64 = 30000.0;
/// 프로세스를 띄우는 값.
fn spare_ms(route: &str) -> f64 {
    if route == "cli" || route == "mcp" { 1000.0 } else { 0.0 }
}

/// 백분위. 올림 순위의 값.
pub fn percentile(values: &[f64], p: usize) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    v[(v.len() - 1).min((v.len() * p).div_ceil(100) - 1)]
}

/// 답을 못 받은 호출은 봇이 기다린 만큼 느리다. 장애 단계의 그런 호출은 R9 가 복구를 본다.
fn rule_r10(acts: &[Act], fault: bool) -> Vec<Breach> {
    let mut groups: IndexMap<(&str, &str), Vec<f64>> = IndexMap::new();
    for a in acts {
        let lost = !matches!(a.status, crate::actors::St::Code(_));
        if a.op != "wait" && (a.status.ok() || (lost && !fault)) {
            let ms = if a.status.ok() { a.ms } else { a.ms.max(SLOW_MS) };
            let kind = if a.route == "screen" {
                "screen"
            } else if READS.contains(&a.op.as_str()) {
                "read"
            } else {
                "write"
            };
            groups.entry((kind, a.route.as_str())).or_default().push(ms);
        }
    }
    let mut out = Vec::new();
    for ((kind, route), ms) in groups {
        let (p95, limit) = (percentile(&ms, 95), limit_ms(kind) + spare_ms(route));
        if ms.len() >= 10 && p95 > limit {
            out.push(Breach::new("R10", format!("{route} {kind} p95 {p95:.0}ms 가 기준 {limit:.0}ms 를 넘었다")));
        }
    }
    out
}

fn rule_r11(acts: &[Act]) -> Vec<Breach> {
    let mut out = Vec::new();
    for a in acts.iter().filter(|a| a.route == "screen") {
        for m in a.result.get("console").and_then(Value::as_array).into_iter().flatten() {
            let m = m.as_str().map_or_else(|| m.to_string(), str::to_owned);
            out.push(Breach::new("R11", format!("화면 오류: {}", m.chars().take(160).collect::<String>())));
        }
        if let Some(f) = a.result.get("failed").filter(|f| !f.is_null() && f.as_str() != Some("")) {
            out.push(Breach::new("R11", format!("화면 동작 {} 실패: {}", a.op, f.as_str().map_or_else(|| f.to_string(), str::to_owned))));
        }
        if let Some(t) = a.result.get("lost_text").and_then(Value::as_str).filter(|t| !t.is_empty()) {
            out.push(Breach::new("R11", format!("사람이 친 글이 사라졌다: {t}")));
        }
    }
    out
}

/// 모든 규칙. `skip` 은 이 판에서 일부러 넘기는 규칙, `since` 는 판이 시작한 DB 시각이다.
pub fn check_all(w: &World, acts: &[Act], skip: &[&str], since: Option<&str>, fault: bool) -> Vec<Breach> {
    let (docs, events, links) = (documents(w), item_events(w), link_events(w, None));
    let items: HashSet<i64> = ids(w, "select id from core.items", "id").into_iter().collect();
    let alive: HashSet<i64> = ids(w, "select id from core.links", "id").into_iter().collect();
    let get = |p: &str| w.get(p);
    let mut found = rule_r1(acts, &docs, &events, &links, &items, &alive);
    found.extend(rule_r2(acts, &docs));
    found.extend(rule_r3(acts, &docs));
    found.extend(rule_r4(acts));
    found.extend(rule_r5(w));
    found.extend(rule_r6(w));
    found.extend(rule_r7(w, &get));
    found.extend(rule_r8(acts, &events, &link_events(w, since)));
    found.extend(rule_r9(w, acts, fault));
    found.extend(rule_r10(acts, fault));
    found.extend(rule_r11(acts));
    found.retain(|b| !skip.contains(&b.rule.as_str()));
    found
}

#[cfg(test)]
mod tests {
    use super::percentile;

    #[test]
    fn percentile_like_python() {
        assert_eq!(percentile(&[], 95), 0.0);
        assert_eq!(percentile(&[3.0, 1.0, 2.0], 50), 2.0);
        let v: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(percentile(&v, 95), 19.0);
        assert_eq!(percentile(&v, 50), 10.0);
    }
}
