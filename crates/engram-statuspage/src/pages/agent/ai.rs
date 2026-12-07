//! AI 담당(`/ai`, 모듈 agent). 자리(원고·리포트·작업판·노트·일정)마다 일을 맡을 AI, 모델, effort, API 폴백과 이달 한도를 고르고,
//! 러너가 남긴 최근 실행 기록을 본다. 모델은 러너가 채운 공식 목록(`/agent/models`)에서만 고른다.
//! 저장은 edit.js 가 `ai` 동작으로 보낸다. 바꾸기는 소유자만 된다(API 가 막는다).

use super::*;
use crate::edits::{AI_EFFORTS, AI_ENGINES, AI_SEATS};

/// 공식 목록에서 이만큼 오래 안 보인 모델은 고르는 칸에서 뺀다(지금 고른 것은 남긴다). 러너는 하루 한 번 채운다.
/// 고를 수 있는 모델 하나 `(이름, 보이는 이름, effort 들)`와 엔진별 목록.
type Pick = (String, String, Vec<String>);
type Picks = Vec<(String, Vec<Pick>)>;

const STALE_DAYS: i64 = 7;
pub const AI_RUNS: usize = 10;

fn seat_name(m: &str) -> &str {
    AI_SEATS.iter().find(|s| s.0 == m).map_or(m, |s| s.1)
}

fn opt_text(v: &Value) -> R<Option<&str>> {
    Ok(if truthy(v) { Some(s_of(v)?) } else { None })
}

/// 고를 수 있는 모델 `(엔진, [(이름, 보이는 이름, effort 들)])`. 엔진마다 가장 최근에 본 날에서 STALE_DAYS 안에 본 것만.
fn pickable(models: &Value) -> R<Picks> {
    let rows = if truthy(models) { items(models)? } else { &[] };
    let mut out: Picks = Vec::new();
    for engine in ["claude", "gemini"] {
        let mine: Vec<&Value> = rows.iter().filter(|r| get(r, "engine").is_ok_and(|e| is(e, engine))).collect();
        let day = |r: &Value| -> R<Option<Date>> { Ok(opt_text(get(r, "seen_at")?)?.and_then(|t| Date::parse(&slice(t, 0, 10)))) };
        let mut newest = None;
        for r in &mine {
            newest = newest.max(day(r)?);
        }
        let mut list = Vec::new();
        for r in mine {
            let fresh = match (newest, day(r)?) {
                (Some(n), Some(d)) => n.since(d) <= STALE_DAYS,
                _ => true,
            };
            let slug = s_of(at(r, "slug")?)?.to_owned();
            let title = opt_text(get(r, "title")?)?.unwrap_or("").to_owned();
            let efforts = match get(r, "efforts")? {
                Value::List(x) => x.iter().filter_map(|e| if let Value::Str(s) = e { Some(s.clone()) } else { None }).collect(),
                _ => Vec::new(),
            };
            if fresh {
                list.push((slug, title, efforts));
            }
        }
        out.push((engine.to_owned(), list));
    }
    Ok(out)
}

/// 화면 JS 가 담당을 바꿀 때 모델 칸을 다시 채우는 자료. `{"claude": [[이름, 보이는 이름, [effort…]]…], …}`.
fn models_json(p: &[(String, Vec<Pick>)]) -> String {
    let d = p
        .iter()
        .map(|(engine, list)| {
            let rows = list
                .iter()
                .map(|(s, t, ef)| Value::List(vec![Value::str(s), Value::str(t), Value::List(ef.iter().map(Value::str).collect())]))
                .collect();
            (engine.clone(), Value::List(rows))
        })
        .collect();
    json::dumps(&Value::Dict(d), false, false)
}

fn option(value: &str, text: &str, on: bool) -> String {
    format!(r#"<option value="{}"{}>{}</option>"#, e(value), if on { " selected" } else { "" }, e(text))
}

/// 모델 칸에 보이는 이름. 보이는 이름이 있으면 그것만 쓴다(좁은 화면에서 잘리지 않게).
fn model_label(slug: &str, title: &str) -> String {
    if title.is_empty() { slug.to_owned() } else { title.to_owned() }
}

/// 이달 API 로 쓴 돈과 폴백 준비 상태 한 줄. `spend` 는 `/agent/spend`(못 읽으면 null).
fn spend_line(spend: &Value, module: &str, engine: &str, model: Option<&str>, fallback: bool, cap: &Value) -> R<String> {
    if !truthy(spend) || !matches!(engine, "claude" | "gemini") {
        return Ok(String::new());
    }
    let seats = match get(spend, "seats")? {
        Value::List(x) => x.clone(),
        _ => Vec::new(),
    };
    let mine = seats.iter().find(|r| get(r, "module").is_ok_and(|m| is(m, module)));
    let usd = match mine {
        Some(r) => str_of(get(r, "usd")?).parse::<f64>().unwrap_or(0.0),
        None => 0.0,
    };
    let cap_t = if matches!(cap, Value::Null) { String::new() } else { format!(" / ${}", str_of(cap)) };
    let mut out = format!(r#"<p class="m aispend">이달 API ${usd:.2}{} (어림)</p>"#, e(&cap_t));
    if fallback {
        let key = truthy(get(get(spend, "keys")?, engine).unwrap_or(&Value::Null));
        let priced = match get(spend, "priced")? {
            Value::List(x) => model.is_some_and(|m| x.iter().any(|v| is(v, m))),
            _ => false,
        };
        let mut why = Vec::new();
        if !key {
            why.push("맥에 API 키 파일이 없어요");
        }
        if model.is_none() {
            why.push("'기본' 모델은 API로 못 돌려요");
        } else if !priced {
            why.push("이 모델은 설정에 단가가 없어요");
        }
        if !why.is_empty() {
            out += &format!(r#"<p class="m aiwarn">지금은 API로 다시 하지 않아요: {}</p>"#, e(&why.join(", ")));
        }
    }
    Ok(out)
}

/// 담당별 한 줄 설명. 화면 JS(edit.js 의 AINOTE)와 같은 말이다. AI 가 맡는 자리는 설명 없이 모델 칸이 보인다.
fn engine_note(engine: &str) -> &'static str {
    match engine {
        "off" => "AI가 맡지 않아요.",
        "grok" => "Grok이 맡아요. 모델은 Grok 쪽 설정을 따라요.",
        _ => "",
    }
}

/// 자리 하나의 줄(공용 `.setrow`). 이름, 담당, 모델, effort 를 한 줄에 두고 API 키 실행은 접어 둔다.
fn seat_row(a: &Value, p: &[(String, Vec<Pick>)], spend: &Value) -> R<String> {
    let module = s_of(at(a, "module")?)?;
    let engine = s_of(at(a, "engine")?)?;
    let model = opt_text(get(a, "model")?)?;
    let effort = opt_text(get(a, "effort")?)?;
    let fallback = truthy(get(a, "fallback")?);
    let cap = get(a, "month_cap_usd")?;
    let ai = matches!(engine, "claude" | "gemini");
    let list: &[Pick] = p.iter().find(|x| x.0 == engine).map_or(&[], |x| &x.1);
    let name = seat_name(module);

    let engines: String = AI_ENGINES.iter().map(|(k, n)| option(k, n, *k == engine)).collect();
    let mut models = option("", "기본 모델", model.is_none());
    for (s, t, _) in list {
        models += &option(s, &model_label(s, t), Some(s.as_str()) == model);
    }
    // 지금 고른 모델이 목록에서 빠졌어도 그대로 보인다(저장하면 DB 가 다시 본다)
    if let Some(m) = model.filter(|m| !list.iter().any(|x| x.0 == *m)) {
        models += &option(m, &format!("{m} (목록에 없음)"), true);
    }
    let allowed: Vec<&str> = match model.and_then(|m| list.iter().find(|x| x.0 == m)) {
        Some((_, _, ef)) => ef.iter().map(String::as_str).collect(),
        None => Vec::new(),
    };
    let mut efforts = option("", "기본 effort", effort.is_none());
    for k in AI_EFFORTS.iter().filter(|k| allowed.contains(k) || effort == Some(**k)) {
        efforts += &option(k, &format!("effort {}", effort_name(k)), effort == Some(*k));
    }
    let labels = match get(a, "labels")? {
        Value::List(x) => x.clone(),
        _ => Vec::new(),
    };
    let by = get(a, "updated_by")?;
    let when = if truthy(by) {
        format!(r#"<p class="m">마지막 수정 {} | {}</p>"#, e(&str_of(by)), e(&short_time(get(a, "updated_at")?)?))
    } else {
        String::new()
    };
    let cap_v = if matches!(cap, Value::Null) { String::new() } else { str_of(cap) };
    let spent = spend_line(spend, module, engine, model, fallback, cap)?;
    Ok(format!(
        r#"<div class="setrow aiseat" data-module="{module}" data-labels="{labels}"><span class="setname">{name}</span><div class="setctl"><select name="engine" aria-label="{name} 담당">{engines}</select><fieldset class="aim"{dis}><select name="model" aria-label="{name} 모델">{models}</select><select name="effort" aria-label="{name} effort"{edis}>{efforts}</select><details class="fold aiapi"><summary>API 키 실행 <span class="aist">{fbt}</span></summary><p class="m">평소에는 이 맥에 로그인된 계정으로 실행해요.</p><label class="aifb"><input type="checkbox" name="fallback"{fb}> 로그인 실패 때 API 키로 실행</label><label>이달 API 한도(달러) <input type="number" name="month_cap_usd" min="0" max="1000" step="1" inputmode="numeric" value="{cap_v}"{need}></label>{spent}{when}</details></fieldset><p class="m aino">{note}</p></div></div>"#,
        module = e(module),
        name = e(name),
        labels = e(&json::dumps(&Value::List(labels), false, false)),
        dis = if ai { "" } else { " disabled" },
        edis = if model.is_none() { " disabled" } else { "" },
        fbt = if fallback { "켜짐" } else { "꺼짐" },
        fb = if fallback { " checked" } else { "" },
        need = if fallback { " required" } else { "" },
        note = e(engine_note(engine)),
    ))
}

fn runs_table(runs: &Value) -> R<String> {
    let rows = if truthy(runs) { items(runs)? } else { &[] };
    if rows.is_empty() {
        return Ok(r#"<section class="card airuns"><h2>최근 실행</h2><p class="m">아직 실행 기록이 없어요</p></section>"#.to_owned());
    }
    let mut body = String::new();
    for r in rows.iter().take(AI_RUNS) {
        let ok = truthy(at(r, "ok")?);
        let engine = str_of(at(r, "engine")?);
        let model = opt_text(get(r, "model")?)?.map_or(String::new(), |m| format!(" | {m}"));
        let effort = opt_text(get(r, "effort")?)?.map_or(String::new(), |m| format!(" | {}", effort_name(m)));
        let how = if is(at(r, "auth")?, "api") { "API 키" } else { "로그인" };
        let err = opt_text(get(r, "error")?)?.map_or(String::new(), |t| format!(" {}", e(t)));
        let ms: i64 = int_of(at(r, "ms")?)?.parse().unwrap_or(0);
        let took = if ms < 1000 { format!("{ms}ms") } else { format!("{:.1}초", ms as f64 / 1000.0) };
        let cost = get(r, "cost_usd")?;
        let cost = if matches!(cost, Value::Null) { "-".to_owned() } else { format!("${}", str_of(cost)) };
        body += &format!(
            r#"<tr><td>{}</td><td>{}</td><td>{}{}{}</td><td>{how}</td><td><span class="{}">{}</span>{err}</td><td>{took}</td><td>{}</td></tr>"#,
            e(&short_time(at(r, "at")?)?),
            e(seat_name(&str_of(at(r, "module")?))),
            e(engine_name(&engine)),
            e(&model),
            e(&effort),
            if ok { "ok" } else { "stop" },
            if ok { "성공" } else { "실패" },
            e(&cost),
        );
    }
    Ok(format!(
        r#"<section class="card airuns"><h2>최근 실행 <span class="c">{}</span></h2><div class="scroll"><table><tr><th>시각</th><th>모듈</th><th>AI</th><th>방식</th><th>결과</th><th>걸린 시간</th><th>비용</th></tr>{body}</table></div><p class="m">비용은 어림값이에요.</p></section>"#,
        rows.len().min(AI_RUNS)
    ))
}

/// `assign` 은 켜진 자리 목록(`/agent/assign`), `models` 는 공식 목록, `runs` 는 최근 실행, `spend` 는 이달 API 비용
/// (`/agent/spend`)이다. 못 읽은 것은 null 이다.
pub fn ai_page(assign: &Value, models: &Value, runs: &Value, spend: &Value) -> R<String> {
    let head = page_head("AI 담당", "");
    if !truthy(assign) {
        return Ok(
            head + r#"<section class="card"><p class="m">AI 담당 정보를 읽지 못했어요. API를 새로 배포했는지 확인해 주세요.</p></section>"#
        );
    }
    let p = pickable(models)?;
    let mut seats = String::new();
    for a in items(assign)? {
        seats += &seat_row(a, &p, spend)?;
    }
    let empty = if p.iter().all(|x| x.1.is_empty()) {
        r#"<p class="m aiempty">모델 목록이 아직 없어요. 맥의 AI 실행기가 하루 한 번 채우면 모델과 effort를 고를 수 있어요. 그동안은 기본 모델로 실행해요.</p>"#
    } else {
        ""
    };
    Ok(format!(
        r#"{head}<div class="sheet ai" data-models="{}"><p class="sub">모듈마다 일을 맡을 AI를 고릅니다. 소유자만 바꿀 수 있어요.</p><section class="card"><form class="aiset fields setrows" novalidate>{empty}{seats}<p class="acts"><button type="submit" class="pri">저장</button></p><p class="msg" role="status"></p></form></section>{}</div>"#,
        e(&models_json(&p)),
        runs_table(runs)?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(s: &str) -> Value {
        json::loads(s).unwrap()
    }

    #[test]
    fn page_shows_seats_models_and_runs() {
        let assign = j(
            r#"[{"module": "manuscript", "engine": "claude", "model": "claude-opus-5-5", "effort": "high", "fallback": true, "month_cap_usd": 0, "labels": ["claude-code"], "updated_by": "user", "updated_at": "2026-11-28T21:00:00+09:00"},
            {"module": "report", "engine": "off", "model": null, "effort": null, "fallback": false, "month_cap_usd": null, "labels": [], "updated_by": null, "updated_at": null}]"#,
        );
        let models = j(
            r#"[{"engine": "claude", "slug": "claude-opus-5-5", "title": "Opus 5.5", "efforts": ["low", "medium", "high"], "seen_at": "2026-11-28T03:00:00+09:00"},
            {"engine": "claude", "slug": "claude-old", "title": "", "efforts": [], "seen_at": "2026-11-01T03:00:00+09:00"},
            {"engine": "gemini", "slug": "gemini-3-pro", "title": "Gemini 3 Pro", "efforts": ["low", "high"], "seen_at": "2026-11-28T03:00:00+09:00"}]"#,
        );
        let runs = j(
            r#"[{"id": 1, "module": "manuscript", "engine": "claude", "model": "claude-opus-5-5", "effort": "high", "auth": "local", "ok": false, "error": "timeout", "ms": 1500, "cost_usd": null, "at": "2026-11-28T21:05:00+09:00"}]"#,
        );
        let spend = j(
            r#"{"month": "2026-11", "seats": [{"module": "manuscript", "usd": 0.2123, "runs": 2}, {"module": "report", "usd": 0, "runs": 0}],
            "keys": {"claude": false, "gemini": true}, "priced": ["claude-opus-5-5"]}"#,
        );
        let html = ai_page(&assign, &models, &runs, &spend).unwrap();
        assert!(html.contains("이달 API $0.21 / $0 (어림)"), "{html}");
        assert!(html.contains("지금은 API로 다시 하지 않아요: 맥에 API 키 파일이 없어요<"), "단가는 있고 키만 없다 {html}");
        // 끈 자리에는 비용 줄이 없다
        assert_eq!(html.matches("aispend").count(), 1, "{html}");
        assert!(html.contains(r#"<span class="setname">원고</span>"#) && html.contains(r#"<span class="setname">리포트</span>"#), "{html}");
        assert!(html.contains(r#"<option value="claude-opus-5-5" selected>Opus 5.5</option>"#), "{html}");
        // 오래 안 보인 모델은 고르는 칸에서 빠진다
        assert!(!html.contains("claude-old"), "{html}");
        // effort 는 그 모델이 받는 것만, max 는 없다
        assert!(html.contains(r#"<option value="high" selected>effort 높음</option>"#) && !html.contains(r#"value="max""#), "{html}");
        assert!(html.contains(r#"name="fallback" checked"#) && html.contains(r#"value="0" required"#), "{html}");
        // 끈 자리는 모델 칸이 잠긴다
        assert!(html.contains(r#"data-module="report""#) && html.contains(r#"<fieldset class="aim" disabled>"#), "{html}");
        assert!(html.contains("실패</span> timeout") && html.contains("1.5초") && html.contains("<td>-</td>"), "{html}");
        assert!(html.contains("마지막 수정 user") && html.contains(r#"API 키 실행 <span class="aist">켜짐</span>"#), "{html}");
        assert!(html.contains("gemini-3-pro"), "모델 자료가 data-models 에 든다 {html}");
    }

    #[test]
    fn page_without_agent_api() {
        let html = ai_page(&Value::Null, &Value::Null, &Value::Null, &Value::Null).unwrap();
        assert!(html.contains("읽지 못했어요"));
        let html =
            ai_page(&j(r#"[{"module": "work", "engine": "grok", "labels": []}]"#), &Value::Null, &Value::Null, &Value::Null).unwrap();
        assert!(
            html.contains("모델 목록이 아직 없어요") && html.contains("아직 실행 기록이 없어요") && html.contains("Grok이 맡아요"),
            "{html}"
        );
    }
}
