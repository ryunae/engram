use std::time::Duration;

use engram_core::agent_conf;
use engram_core::pg::lit_str;
use engram_ops::pg::Pg;
use serde_json::{Value, json};

use super::Worker;

/// 답 상한(토큰). 생각 토큰도 여기에 든다. 한도를 셀 때 이만큼 나온다고 본다.
pub const MAX_OUT: u64 = 16_000;
const TIMEOUT: Duration = Duration::from_secs(300);
const ANTHROPIC: &str = "https://api.anthropic.com/v1/messages";
const ANTHROPIC_VERSION: &str = "2026-10-21";
const GEMINI: &str = "https://generativelanguage.googleapis.com/v1beta/models";

pub struct Call {
    key: String,
    price: (f64, f64),
    model: String,
    pub spent: f64,
}

/// API 답에서 (글, 입력 토큰, 출력 토큰).
type Reader = fn(&Value) -> (Result<String, String>, u64, u64);

pub struct Got {
    pub text: String,
    pub cost: f64,
}

/// DB 의 numeric(10,4) 로. 어림값은 올려서 적는다.
pub fn usd(x: f64) -> String {
    format!("{:.4}", (x * 10_000.0).ceil() / 10_000.0)
}

/// 이달 이 자리가 API 로 쓴 어림 비용.
fn spent(pg: &Pg, module: &str) -> Result<f64, String> {
    let v =
        pg.scalar(&format!("select agent.spend_month(array[{}]) -> 'seats' -> 0 ->> 'usd'", lit_str(module))).map_err(|e| e.to_string())?;
    v.trim().parse::<f64>().map_err(|_| format!("이달 쓴 돈을 못 읽음: {v}"))
}

/// 프롬프트가 들 수 있는 가장 많은 입력 토큰. 한국어는 한 글자가 한 토큰을 넘는 일이 드물어 글자 수로 센다.
pub fn worst(price: (f64, f64), prompt_chars: usize) -> f64 {
    agent_conf::cost(price, prompt_chars as u64, MAX_OUT)
}

/// 보내도 되는지 본다. 안 되면 까닭 한 줄. 이달 쓴 돈은 키까지 맞을 때만 DB 에서 읽는다.
pub fn gate(pg: &Pg, raw: &toml::Table, module: &str, w: &Worker, prompt_chars: usize) -> Result<Call, String> {
    let (key, price, model) = ready(raw, w)?;
    let spent = spent(pg, module)?;
    room(w.cap.unwrap_or(0), spent, worst(price, prompt_chars))?;
    Ok(Call { key, price, model, spent })
}

/// 자리 설정과 맥 설정으로 보낼 수 있는지: 폴백·한도·모델·단가·키 파일.
pub fn ready(raw: &toml::Table, w: &Worker) -> Result<(String, (f64, f64), String), String> {
    if !w.fallback {
        return Err("폴백이 꺼짐".to_owned());
    }
    w.cap.ok_or("이달 한도가 없음")?;
    let model = w.model.clone().ok_or("모델을 고르지 않음(API 는 「기본」으로 못 돌림)")?;
    let price = agent_conf::price(raw, &model).ok_or_else(|| format!("{model} 단가가 설정 [agent.price] 에 없음"))?;
    let path = agent_conf::key_path(raw, w.engine).ok_or("키를 쓰지 않는 엔진")?;
    let text = std::fs::read_to_string(&path).map_err(|_| format!("키 파일 {} 이 없음", path.display()))?;
    let key = text.lines().next().unwrap_or("").trim().to_owned();
    if key.is_empty() {
        return Err(format!("키 파일 {} 이 비어 있음", path.display()));
    }
    Ok((key, price, model))
}

/// 이달 쓴 돈에 이번 최대 비용을 더해도 한도 안인지.
pub fn room(cap: i64, spent: f64, most: f64) -> Result<(), String> {
    if spent + most > cap as f64 {
        return Err(format!("이달 ${spent:.2} 썼고 이번에 많게는 ${most:.2} 라 한도 ${cap} 를 넘을 수 있음"));
    }
    Ok(())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(TIMEOUT).timeout_write(TIMEOUT).redirects(0).build()
}

/// HTTP 답을 JSON 으로. 실패면 상태와 회사가 준 까닭 한 줄(키는 담지 않는다).
fn post(req: ureq::Request, body: &Value) -> Result<Value, String> {
    let resp = match req.set("content-type", "application/json").send_string(&body.to_string()) {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            let v: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
            let why = v.pointer("/error/message").and_then(Value::as_str).unwrap_or("").chars().take(120).collect::<String>();
            return Err(format!("API {code}: {why}"));
        }
        Err(ureq::Error::Transport(t)) => return Err(format!("API 에 못 닿음: {}", t.kind())),
    };
    let text = resp.into_string().map_err(|e| format!("API 답을 못 읽음: {e}"))?;
    serde_json::from_str(&text).map_err(|_| "API 답이 JSON 이 아님".to_owned())
}

/// Anthropic Messages API 의 몸. 생각은 모델 기본(adaptive), effort 는 고른 것만.
pub fn anthropic_body(model: &str, effort: Option<&str>, prompt: &str) -> Value {
    let mut b = json!({"model": model, "max_tokens": MAX_OUT, "messages": [{"role": "user", "content": prompt}]});
    if let Some(e) = effort {
        b["output_config"] = json!({"effort": e});
    }
    b
}

/// 글과 (입력, 출력) 토큰. 거절·잘림은 실패다(쓴 토큰은 돌려준다).
pub fn anthropic_read(v: &Value) -> (Result<String, String>, u64, u64) {
    let u = |k: &str| v.pointer(&format!("/usage/{k}")).and_then(Value::as_u64).unwrap_or(0);
    let input = u("input_tokens") + u("cache_creation_input_tokens") + u("cache_read_input_tokens");
    let output = u("output_tokens");
    let text: String = v
        .get("content")
        .and_then(Value::as_array)
        .map(|c| c.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect())
        .unwrap_or_default();
    let res = match v.get("stop_reason").and_then(Value::as_str) {
        Some("refusal") => Err("API 가 답을 거절함(refusal)".to_owned()),
        Some("max_tokens") => Err(format!("API 답이 {MAX_OUT} 토큰에서 잘림")),
        _ if text.trim().is_empty() => Err("API 답에 글이 없음".to_owned()),
        _ => Ok(text),
    };
    (res, input, output)
}

/// Gemini generateContent 의 몸. effort 는 thinkingLevel 로(max 는 high). 모델마다 받는 단계가 달라 못 받으면 400 이다.
pub fn gemini_body(effort: Option<&str>, prompt: &str) -> Value {
    let mut gc = json!({"maxOutputTokens": MAX_OUT});
    if let Some(e) = effort {
        gc["thinkingConfig"] = json!({"thinkingLevel": if e == "max" { "high" } else { e }});
    }
    json!({"contents": [{"role": "user", "parts": [{"text": prompt}]}], "generationConfig": gc})
}

pub fn gemini_read(v: &Value) -> (Result<String, String>, u64, u64) {
    let u = |k: &str| v.pointer(&format!("/usageMetadata/{k}")).and_then(Value::as_u64).unwrap_or(0);
    let input = u("promptTokenCount");
    let output = u("candidatesTokenCount") + u("thoughtsTokenCount");
    let cand = v.pointer("/candidates/0");
    let text: String = cand
        .and_then(|c| c.pointer("/content/parts"))
        .and_then(Value::as_array)
        .map(|p| p.iter().filter(|x| x["thought"] != true).filter_map(|x| x["text"].as_str()).collect())
        .unwrap_or_default();
    let finish = cand.and_then(|c| c.get("finishReason")).and_then(Value::as_str).unwrap_or("");
    let res = match finish {
        "MAX_TOKENS" => Err(format!("API 답이 {MAX_OUT} 토큰에서 잘림")),
        _ if text.trim().is_empty() => Err(format!("API 답에 글이 없음({})", if finish.is_empty() { "까닭 없음" } else { finish })),
        _ => Ok(text),
    };
    (res, input, output)
}

/// Gemini 주소에 넣을 모델 이름. `models/` 앞머리는 떼고, 경로를 바꿀 글자는 받지 않는다.
pub fn gemini_model(slug: &str) -> Result<&str, String> {
    let m = slug.strip_prefix("models/").unwrap_or(slug);
    if m.is_empty() || !m.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) {
        return Err(format!("Gemini 모델 이름 {slug} 을 주소에 못 씀"));
    }
    Ok(m)
}

/// 한 번 보낸다. 실패해도 쓴 돈을 알면 함께 돌려준다.
pub fn send(c: &Call, w: &Worker, prompt: &str) -> Result<Got, (String, Option<f64>)> {
    let effort = w.effort.as_deref();
    let (v, read): (Value, Reader) = match w.engine {
        "claude" => {
            let req = agent().post(ANTHROPIC).set("x-api-key", &c.key).set("anthropic-version", ANTHROPIC_VERSION);
            (post(req, &anthropic_body(&c.model, effort, prompt)).map_err(|e| (e, None))?, anthropic_read)
        }
        "gemini" => {
            let m = gemini_model(&c.model).map_err(|e| (e, None))?;
            let req = agent().post(&format!("{GEMINI}/{m}:generateContent")).set("x-goog-api-key", &c.key);
            (post(req, &gemini_body(effort, prompt)).map_err(|e| (e, None))?, gemini_read)
        }
        other => return Err((format!("API 가 없는 엔진 {other}"), None)),
    };
    let (text, input, output) = read(&v);
    let cost = agent_conf::cost(c.price, input, output);
    match text {
        Ok(text) => Ok(Got { text, cost }),
        Err(e) => Err((e, Some(cost))),
    }
}
