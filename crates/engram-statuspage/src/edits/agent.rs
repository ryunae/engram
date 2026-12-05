//! AI 담당(모듈 agent)의 화면 동작: `ai`(/ai 자리 하나), `rread`(대시보드 리포트 읽음), `aijob`(원고 「맡기기」).

use super::*;

/// AI 담당 화면의 자리, 담당, effort. API(`engram-api` 의 agent.rs)와 같은 값이다. 자리 이름은 화면에 보이는 이름이다.
pub const AI_SEATS: [(&str, &str); 5] =
    [("manuscript", "원고"), ("report", "리포트"), ("work", "작업판"), ("notes", "노트"), ("calendar", "일정")];
pub use crate::pages::AI_ENGINES;
pub const AI_EFFORTS: [&str; 4] = ["low", "medium", "high", "max"];
/// 이달 API 한도(달러). API 와 DB 도 같은 범위에서 거절한다.
pub const AI_CAP_TOP: i128 = 1000;
/// 원고 「맡기기」가 고르는 일. API 의 `JOB_KINDS`, 실행기의 `MS_JOBS`, 원고 화면의 `AI_JOBS` 와 같은 이름이다.
pub const AI_JOB_KINDS: [&str; 4] = ["check", "polish", "continue", "synopsis"];

/// agent 동작의 칸. 여기 없는 칸은 코어 `field` 가 본다.
pub(super) fn agent_field(k: &str, v: &Value) -> Option<F<Value>> {
    Some(match k {
        // report 는 리포트 번호, scene 은 원고 글 id 다
        "report" | "scene" => item_id(v),
        "job" => one_of(v, &AI_JOB_KINDS),
        "module" => one_of(v, &AI_SEATS.map(|s| s.0)),
        "engine" => one_of(v, &AI_ENGINES.map(|s| s.0)),
        "model" => nullable(v, model_slug),
        "effort" => nullable(v, effort),
        "fallback" => flag(v),
        "month_cap_usd" => nullable(v, cap),
        "labels" => actor_labels(v),
        _ => return None,
    })
}

/// 공식 목록의 모델 이름(078 의 `slug` 모양). 목록에 있는지는 DB 가 본다.
fn model_slug(v: &Value) -> F<Value> {
    let b = text(v)?.as_bytes();
    let ok = (1..=100).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || b"._:/@-".contains(c));
    if ok { Ok(v.clone()) } else { Err(Bad) }
}

fn effort(v: &Value) -> F<Value> {
    one_of(v, &AI_EFFORTS)
}

fn cap(v: &Value) -> F<Value> {
    if int_in(v, 0, AI_CAP_TOP) { Ok(v.clone()) } else { Err(Bad) }
}

/// 자리에 쓰는 이름표들. 설정에 있는 이름표인지는 API 가 본다.
fn actor_labels(v: &Value) -> F<Value> {
    let x = list(v)?;
    if x.len() > 20 {
        return Err(Bad);
    }
    let mut seen = indexmap::IndexSet::new();
    for l in x {
        let t = text(l)?;
        if !(1..=64).contains(&chars(t)) || hides(t, "") || t.chars().any(char::is_whitespace) {
            return Err(Bad);
        }
        seen.insert(t.to_owned());
    }
    Ok(Value::List(seen.into_iter().map(Value::Str).collect()))
}

/// AI 담당 한 자리. 이름표는 소유자다(API 가 소유자만 받는다).
pub(super) fn ai_assign(e: &Edit, owner: &str) -> R<Api> {
    Ok(("POST", "/agent/assign", merged(vec![("actor", Value::str(owner))], &e.changes)))
}

/// 리포트 읽음. 이름표는 소유자다(API 가 소유자만 받는다).
pub(super) fn report_read(e: &Edit, owner: &str) -> R<Api> {
    Ok(("POST", "/agent/report/read", Value::dict([("actor", Value::str(owner)), ("id", entry(&e.changes, "report")?.clone())])))
}

/// 원고 글 하나에 일을 맡긴다. 이름표는 소유자다(API 가 소유자만 받는다). `job` 이 없으면 일관성 검사다(옛 화면).
pub(super) fn ai_job(e: &Edit, owner: &str) -> R<Api> {
    let kind = e.changes.get("job").cloned().unwrap_or_else(|| Value::str("check"));
    Ok((
        "POST",
        "/agent/job",
        Value::dict([
            ("actor", Value::str(owner)),
            ("module", Value::str("manuscript")),
            ("kind", kind),
            ("target", entry(&e.changes, "scene")?.clone()),
        ]),
    ))
}

/// 저장한 뒤의 자리 한 줄(`agent.assign_list` 의 모양).
pub(super) fn ai_answer(out: &Value) -> R<Value> {
    Ok(Value::dict([("assign", out.clone())]))
}

pub(super) static OPS: &[Op] = &[
    // AI 담당 화면(/ai). 자리 하나의 담당을 통째로 바꾼다. 빠진 칸은 API 가 비우므로 화면은 이름표까지 다 보낸다
    Op {
        name: "ai",
        needs: &["module", "engine"],
        may: &["model", "effort", "fallback", "month_cap_usd", "labels"],
        call: ai_assign,
        answer: ai_answer,
        ..BASE
    },
    // 대시보드 「AI 리포트」 카드의 「읽음」. 그 앞의 안 읽은 리포트도 함께 읽음이 된다
    // report 는 리포트 번호다(항목 id 가 아니어서 id 칸을 쓰지 않는다)
    Op { name: "rread", needs: &["report"], call: report_read, answer: plain_answer, ..BASE },
    // 원고 AI 칸의 「맡기기」. /ai 에서 정한 담당에게 이 글의 일(job: 일관성 검사·다듬기·이어 쓰기·장면 요약)을 맡긴다(맥의 engram-agent jobs 가 돌린다)
    // scene 은 원고 글 id 다(맡긴 일의 대상이라 id 칸과 판 검사를 쓰지 않는다)
    Op { name: "aijob", needs: &["scene"], may: &["job"], call: ai_job, answer: plain_answer, ..BASE },
];
