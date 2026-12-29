use std::process::{Command, Stdio};
use std::time::Duration;

use engram_core::agent_conf;
use engram_core::pg::lit_str;
use serde_json::Value;

use super::{HIDDEN_ENV, out};

const EFFORTS: [&str; 4] = ["low", "medium", "high", "max"];
const TOP: usize = 200;
const PAGES: usize = 10;

#[derive(Debug, PartialEq)]
pub struct Model {
    pub engine: &'static str,
    pub slug: String,
    pub title: String,
    pub efforts: Vec<&'static str>,
}

/// DB 가 받는 이름(078 의 check 와 같다).
pub fn slug_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 100 && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_alphanumeric() || b"._:/@-".contains(c))
}

fn title(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(100).collect()
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).redirects(0).build()
}

fn get(req: ureq::Request) -> Result<Value, String> {
    match req.call() {
        Ok(r) => r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).ok_or_else(|| "목록 답이 JSON 이 아님".to_owned()),
        Err(ureq::Error::Status(code, _)) => Err(format!("목록 API {code}")),
        Err(ureq::Error::Transport(t)) => Err(format!("목록 API 에 못 닿음: {}", t.kind())),
    }
}

/// Anthropic 목록 한 쪽. effort 는 capabilities.effort 에서 DB 가 받는 단계만.
pub fn anthropic_page(v: &Value) -> Vec<Model> {
    let rows = v.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.iter()
        .filter_map(|m| {
            let slug = m.get("id")?.as_str()?.to_owned();
            if !slug_ok(&slug) {
                return None;
            }
            let eff = m.pointer("/capabilities/effort");
            let on = |k: &str| eff.and_then(|e| e.pointer(&format!("/{k}/supported"))).and_then(Value::as_bool) == Some(true);
            let efforts = if eff.and_then(|e| e.get("supported")).and_then(Value::as_bool) == Some(true) {
                EFFORTS.iter().copied().filter(|k| on(k)).collect()
            } else {
                Vec::new()
            };
            Some(Model { engine: "claude", title: title(m.get("display_name").and_then(Value::as_str).unwrap_or("")), slug, efforts })
        })
        .collect()
}

/// Gemini models.list 한 쪽. generateContent 를 받는 gemini 모델만. 생각을 받는 모델은 low·high(모든 Gemini 3 가 받는 단계).
pub fn gemini_page(v: &Value) -> Vec<Model> {
    let rows = v.get("models").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.iter()
        .filter_map(|m| {
            let name = m.get("name")?.as_str()?;
            let slug = name.strip_prefix("models/").unwrap_or(name).to_owned();
            let makes =
                m.get("supportedGenerationMethods").and_then(Value::as_array).is_some_and(|x| x.iter().any(|g| g == "generateContent"));
            if !makes || !slug.starts_with("gemini") || !slug_ok(&slug) {
                return None;
            }
            let efforts = if m.get("thinking").and_then(Value::as_bool) == Some(true) { vec!["low", "high"] } else { Vec::new() };
            Some(Model { engine: "gemini", title: title(m.get("displayName").and_then(Value::as_str).unwrap_or("")), slug, efforts })
        })
        .collect()
}

/// `agy models` 출력(`슬러그<TAB>표시 이름` 줄)에서 gemini 모델만. 첫 줄 안내나 모양이 다른 줄은 버린다.
/// agy 는 effort 를 슬러그 끝(`-low`·`-medium`·`-high`…)에 붙여 내고, 그런 슬러그에 `--effort` 를 또 주면 거절한다.
/// 그래서 접미사를 떼어 바탕 모델 하나로 묶고, 붙어 있던 단계를 efforts 로 둔다(`--model 바탕 --effort 단계`).
/// 접미사가 없는 모델은 그대로, efforts 는 비운다.
pub fn agy_lines(text: &str) -> Vec<Model> {
    let mut out: Vec<Model> = Vec::new();
    for line in text.lines() {
        let mut cols = line.trim().splitn(2, |c: char| c == '\t' || c.is_whitespace());
        let word = cols.next().unwrap_or("").trim_start_matches(['*', '-', '>']).trim_end_matches([',', ':']);
        let name = cols.next().unwrap_or("").trim();
        if !word.starts_with("gemini") || !slug_ok(word) {
            continue;
        }
        let (base, effort) = split_effort(word);
        let name = name.trim_end_matches(" (default)");
        let name = match name.rfind(" (") {
            Some(i) if effort.is_some() && name.ends_with(')') => &name[..i],
            _ => name,
        };
        let i = match out.iter().position(|m| m.slug == base) {
            Some(i) => i,
            None => {
                out.push(Model { engine: "gemini", slug: base.to_owned(), title: title(name), efforts: Vec::new() });
                out.len() - 1
            }
        };
        if let Some(e) = effort
            && !out[i].efforts.contains(&e)
        {
            out[i].efforts.push(e);
        }
    }
    for m in &mut out {
        m.efforts.sort_by_key(|e| EFFORTS.iter().position(|x| x == e));
    }
    out
}

/// `gemini-3.8-flash-medium` → (`gemini-3.8-flash`, Some("medium")). xhigh 처럼 DB 가 안 받는 단계는 접미사로 보지 않는다.
pub fn split_effort(slug: &str) -> (&str, Option<&'static str>) {
    for e in EFFORTS {
        if let Some(base) = slug.strip_suffix(e).and_then(|b| b.strip_suffix('-'))
            && !base.is_empty()
        {
            return (base, Some(e));
        }
    }
    (slug, None)
}

/// 키가 없을 때 Claude Code 가 받는 별칭. API 폴백에는 못 쓴다(단가가 없다).
pub fn claude_aliases() -> Vec<Model> {
    [("opus", "Opus(최신)"), ("sonnet", "Sonnet(최신)"), ("haiku", "Haiku(최신)")]
        .map(|(s, t)| Model { engine: "claude", slug: s.to_owned(), title: t.to_owned(), efforts: EFFORTS.to_vec() })
        .into()
}

fn key(raw: &toml::Table, engine: &str) -> Option<String> {
    let p = agent_conf::key_path(raw, engine)?;
    let k = std::fs::read_to_string(p).ok()?.lines().next()?.trim().to_owned();
    (!k.is_empty()).then_some(k)
}

fn claude(raw: &toml::Table) -> Result<Vec<Model>, String> {
    let Some(k) = key(raw, "claude") else { return Ok(claude_aliases()) };
    let mut all = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..PAGES {
        let mut req = agent()
            .get("https://api.anthropic.com/v1/models")
            .set("x-api-key", &k)
            .set("anthropic-version", "2026-10-21")
            .query("limit", "1000");
        if let Some(a) = &after {
            req = req.query("after_id", a);
        }
        let v = get(req)?;
        all.extend(anthropic_page(&v));
        match (v.get("has_more").and_then(Value::as_bool), v.get("last_id").and_then(Value::as_str)) {
            (Some(true), Some(last)) => after = Some(last.to_owned()),
            _ => break,
        }
    }
    Ok(all)
}

fn gemini(raw: &toml::Table) -> Result<Vec<Model>, String> {
    let Some(k) = key(raw, "gemini") else { return agy() };
    let mut all = Vec::new();
    let mut page: Option<String> = None;
    for _ in 0..PAGES {
        let mut req =
            agent().get("https://generativelanguage.googleapis.com/v1beta/models").set("x-goog-api-key", &k).query("pageSize", "1000");
        if let Some(p) = &page {
            req = req.query("pageToken", p);
        }
        let v = get(req)?;
        all.extend(gemini_page(&v));
        match v.get("nextPageToken").and_then(Value::as_str).filter(|t| !t.is_empty()) {
            Some(t) => page = Some(t.to_owned()),
            None => break,
        }
    }
    Ok(all)
}

fn agy() -> Result<Vec<Model>, String> {
    let mut c = Command::new("agy");
    for k in HIDDEN_ENV {
        c.env_remove(k);
    }
    let o = c.arg("models").current_dir(std::env::temp_dir()).stdin(Stdio::null()).output().map_err(|e| format!("agy 를 못 띄움: {e}"))?;
    if !o.status.success() {
        return Err(format!("agy models 종료 {}", o.status.code().unwrap_or(-1)));
    }
    let got = agy_lines(&String::from_utf8_lossy(&o.stdout));
    if got.is_empty() {
        return Err("agy models 출력에서 gemini 모델을 못 찾음".to_owned());
    }
    Ok(got)
}

pub fn upsert_sql(rows: &[Model]) -> String {
    let values: Vec<String> = rows
        .iter()
        .map(|m| {
            let ef: Vec<String> = m.efforts.iter().map(|e| lit_str(e)).collect();
            format!("({}, {}, {}, array[{}]::text[])", lit_str(m.engine), lit_str(&m.slug), lit_str(&m.title), ef.join(", "))
        })
        .collect();
    format!(
        "with x as (insert into agent.models as m (engine, slug, title, efforts) values {} \
             on conflict (engine, slug) do update set title = excluded.title, efforts = excluded.efforts, seen_at = now() returning 1) \
             select count(*) from x",
        values.join(", ")
    )
}

/// 엔진마다 목록을 읽어 넣는다. 한 엔진이 실패해도 다른 엔진은 넣고, 하나라도 실패하면 1 로 끝난다.
pub fn refresh(pg: &engram_ops::pg::Pg, raw: &toml::Table, dry: bool) -> Result<u8, String> {
    let mut code = 0;
    for (engine, got) in [("claude", claude(raw)), ("gemini", gemini(raw))] {
        let mut rows = match got {
            Ok(r) => r,
            Err(e) => {
                super::err(&format!("engram-agent: {engine} 모델 목록을 못 읽음: {e}"));
                code = 1;
                continue;
            }
        };
        rows.truncate(TOP);
        if rows.is_empty() {
            out(&format!("{engine}: 모델이 없음(그대로 둠)"));
            continue;
        }
        let names: Vec<&str> = rows.iter().map(|m| m.slug.as_str()).collect();
        if dry {
            out(&format!("{engine} {}개: {}", rows.len(), names.join(", ")));
            continue;
        }
        pg.scalar(&upsert_sql(&rows)).map_err(|e| e.to_string())?;
        out(&format!("{engine} {}개를 넣음", rows.len()));
    }
    Ok(code)
}
