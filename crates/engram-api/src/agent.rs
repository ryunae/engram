//! AI 담당(`/agent`, 모듈 `agent`). 모듈마다 맡을 AI·모델·effort 를 고르고, 러너가 남긴 모델 목록과 실행 기록을 읽는다.
//! 일은 스키마 `agent` 의 함수가 한다. 바꾸기는 소유자만 한다. 키·토큰 같은 비밀값은 받지도 남기지도 않는다.

use engram_core::json::Value;
use engram_core::pg::{lit_bool, lit_opt, lit_str};

use crate::App;
use crate::args::{first, need_int, need_limit, need_str, opt_int, opt_str, text_array};
use crate::fail::{D, Q, R, bad, reject};

/// AI 에게 맡길 수 있는 일의 자리. 원고·작업판은 그 모듈이 꺼지면 빠진다. 리포트·노트·일정은 코어를 읽는다.
const SEATS: [&str; 5] = ["manuscript", "report", "work", "notes", "calendar"];
const ENGINES: [&str; 4] = ["off", "grok", "claude", "gemini"];
const EFFORTS: [&str; 4] = ["low", "medium", "high", "max"];
/// 이달 API 한도(달러, 정수). DB 도 같은 범위에서 거절한다.
const CAP_TOP: i64 = 1000;
const LABELS_TOP: usize = 20;
/// 자리마다 맡길 수 있는 일. 실행기(`engram-agent jobs`)가 아는 것만 둔다. 원고는 일관성 검사(지적으로 올림)와
/// 다듬기·이어 쓰기·장면 요약(제안으로 올림. 본문은 그대로이고 사용자가 수락·거절한다)이다.
const JOB_KINDS: [(&str, &[&str]); 1] = [("manuscript", &["check", "polish", "continue", "synopsis"])];

impl App {
    /// 지금 켜진 자리. 꺼진 모듈의 자리는 보이지도 바뀌지도 않는다.
    fn seats(&self) -> Vec<String> {
        SEATS.iter().filter(|s| matches!(**s, "report" | "notes" | "calendar") || self.modules.is_on(s)).map(|s| (*s).to_owned()).collect()
    }

    pub async fn agent_assign(&self, _q: &Q) -> R {
        self.sj(&format!("select agent.assign_list({})", text_array(&self.seats()))).await
    }

    /// 자리 하나의 담당을 통째로 바꾼다. 빠진 칸은 비운다(끔·없음).
    pub async fn agent_assign_set(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let module = need_str(&d, "module")?;
        if !self.seats().iter().any(|s| s == module) {
            return Err(reject("unknown_module"));
        }
        let engine = need_str(&d, "engine")?;
        if !ENGINES.contains(&engine) {
            return Err(bad("engine 은 off, grok, claude, gemini"));
        }
        let model = opt_str(&d, "model")?.filter(|m| !m.is_empty());
        let effort = opt_str(&d, "effort")?.filter(|e| !e.is_empty());
        if effort.is_some_and(|e| !EFFORTS.contains(&e)) {
            return Err(bad("effort 는 low, medium, high, max"));
        }
        let fallback = match d.get("fallback") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(bad("fallback 은 true/false")),
        };
        // 0 도 한도다(폴백을 켜 두고 막기). opt_int 는 0 을 받지 않아 따로 본다
        let cap = match d.get("month_cap_usd") {
            Some(Value::Int(n)) if n == "0" => Some(0),
            _ => opt_int(&d, "month_cap_usd")?,
        };
        if cap.is_some_and(|c| c > CAP_TOP) {
            return Err(bad(format!("month_cap_usd 는 0~{CAP_TOP}")));
        }
        let labels = labels(&d)?;
        if let Some(l) = labels.iter().find(|l| !self.listed_actor(l)) {
            return Err(bad(format!("labels 에 설정에 없는 이름표 {l}")));
        }
        self.sj(&format!(
            "select agent.assign_set({w}, {}, {}, {}, {}, {}, {}, {})",
            lit_str(module),
            lit_str(engine),
            lit_opt(model),
            lit_opt(effort),
            lit_bool(fallback),
            cap.map_or("null".to_owned(), |c| c.to_string()),
            text_array(&labels),
        ))
        .await
    }

    pub async fn agent_models(&self, q: &Q) -> R {
        let engine = match first(q, "engine") {
            None => None,
            Some(e) if matches!(e, "claude" | "gemini") => Some(e),
            Some(_) => return Err(bad("engine 은 claude, gemini")),
        };
        self.sj(&format!("select agent.model_list({})", lit_opt(engine))).await
    }

    pub async fn agent_runs(&self, q: &Q) -> R {
        let module = first(q, "module");
        if module.is_some_and(|m| !SEATS.contains(&m)) {
            return Err(reject("unknown_module"));
        }
        let limit = need_limit(q, 20, 200, "limit")?;
        self.sj(&format!("select agent.run_list({}, {limit})", lit_opt(module))).await
    }

    /// 이달 API 키로 쓴 어림 비용(자리별), 키 파일이 있는 엔진, 단가가 있는 모델. 키 값은 읽지 않는다.
    pub async fn agent_spend(&self, _q: &Q) -> R {
        let keys = ["claude", "gemini"]
            .iter()
            .map(|e| format!("{}, {}", lit_str(e), lit_bool(engram_core::agent_conf::has_key(&self.raw, e))))
            .collect::<Vec<_>>()
            .join(", ");
        self.sj(&format!(
            "select agent.spend_month({}) || jsonb_build_object('keys', jsonb_build_object({keys}), 'priced', to_jsonb({}))",
            text_array(&self.seats()),
            text_array(&engram_core::agent_conf::priced(&self.raw)),
        ))
        .await
    }

    /// 리포트 자리가 만든 하루 리포트, 새 날부터. `unread` 는 안 읽은 수 전체다.
    pub async fn agent_reports(&self, q: &Q) -> R {
        let limit = need_limit(q, 7, 60, "limit")?;
        self.sj(&format!("select agent.report_list('daily', {limit})")).await
    }

    /// 자리에 일을 맡긴다(화면의 「맡기기」). 맥의 실행기(`engram-agent jobs`)가 줄을 집어 돌린다. 소유자만 누른다.
    /// 같은 일이 이미 기다리는 중이면 그것을 돌려준다(`again`).
    pub async fn agent_job_ask(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let module = need_str(&d, "module")?;
        if !self.seats().iter().any(|s| s == module) {
            return Err(reject("unknown_module"));
        }
        let kind = need_str(&d, "kind")?;
        let Some((_, kinds)) = JOB_KINDS.iter().find(|(m, _)| *m == module) else {
            return Err(bad(format!("{module} 자리는 맡길 일이 없다")));
        };
        if !kinds.contains(&kind) {
            return Err(bad(format!("kind 는 {}", kinds.join(", "))));
        }
        let target = need_int(&d, "target")?;
        self.sj(&format!("select agent.job_ask({w}, {}, {}, {target})", lit_str(module), lit_str(kind))).await
    }

    /// 맡긴 일, 새 것부터. `module`·`target` 으로 좁힌다.
    pub async fn agent_jobs(&self, q: &Q) -> R {
        let module = first(q, "module");
        if module.is_some_and(|m| !SEATS.contains(&m)) {
            return Err(reject("unknown_module"));
        }
        let target = match first(q, "target") {
            None => None,
            Some(t) if !t.is_empty() && t.len() <= 18 && t.bytes().all(|b| b.is_ascii_digit()) => t.parse::<i64>().ok(),
            Some(_) => return Err(bad("target 은 숫자")),
        };
        let limit = need_limit(q, 10, 100, "limit")?;
        self.sj(&format!("select agent.job_list({}, {}, {limit})", lit_opt(module), target.map_or("null".to_owned(), |t| t.to_string())))
            .await
    }

    /// 리포트 하나를 읽음으로. 안 읽은 것이 쌓이면 실행기가 새로 만들지 않으니, 소유자만 누른다.
    pub async fn agent_report_read(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let id = need_int(&d, "id")?;
        self.sj(&format!("select agent.report_read({w}, {id})")).await
    }
}

/// 이 자리에 쓸 수 있는 이름표(grokbot 이름표 등). 같은 이름은 한 번만.
fn labels(d: &D) -> R<Vec<String>> {
    let wrong = || bad("labels 는 이름표 목록");
    let items = match d.get("labels") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::List(items)) => items,
        Some(_) => return Err(wrong()),
    };
    let mut out: Vec<String> = Vec::new();
    for x in items {
        let Value::Str(l) = x else { return Err(wrong()) };
        if l.is_empty() || l.chars().count() > 64 {
            return Err(wrong());
        }
        if !out.contains(l) {
            out.push(l.clone());
        }
    }
    if out.len() > LABELS_TOP {
        return Err(bad(format!("labels 는 {LABELS_TOP}개까지")));
    }
    Ok(out)
}
